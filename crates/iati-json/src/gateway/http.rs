// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use super::*;
use reqwest::{Client, header::HeaderValue, redirect};
use std::time::Duration;
impl Collection {
    fn path(self) -> &'static str {
        match self {
            Self::Activity => "activity",
            Self::Transaction => "transaction",
            Self::Budget => "budget",
        }
    }
    fn fields(self) -> &'static str {
        match self {
            Self::Activity => {
                "id,iati_identifier,iati_activities_document_id,iati_activities_document_hash,dataset_version,iati_json"
            }
            Self::Transaction => {
                "id,iati_identifier,iati_activities_document_id,iati_activities_document_hash,dataset_version,transaction_transaction_type_code,transaction_transaction_date_iso_date,transaction_value,transaction_value_currency,transaction_value_value_date"
            }
            Self::Budget => {
                "id,iati_identifier,iati_activities_document_id,iati_activities_document_hash,dataset_version,budget_type,budget_period_start_iso_date,budget_period_end_iso_date,budget_value,budget_value_currency,budget_value_value_date"
            }
        }
    }
}
/// An immutable query to the official HTTPS endpoint. Retries transient errors twice.
pub struct Pager {
    client: Client,
    key: HeaderValue,
    query: String,
    filter: Option<String>,
    progress: Progress,
    endpoint: String,
}
impl Pager {
    pub fn new(
        key: &str,
        collection: Collection,
        query: &str,
        filter: Option<&str>,
        rows: u16,
    ) -> Result<Self> {
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(E::InvalidKey);
        }
        if [Some(query), filter]
            .into_iter()
            .flatten()
            .any(|v| v.trim().is_empty() || v.contains(key))
        {
            return Err(E::InvalidQuery);
        }
        let mut header = HeaderValue::from_str(key).map_err(|_| E::InvalidKey)?;
        header.set_sensitive(true);
        let client = Client::builder()
            .https_only(true)
            .redirect(redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(45))
            .build()
            .map_err(|_| E::Network)?;
        Ok(Self {
            client,
            key: header,
            query: query.to_owned(),
            filter: filter.map(str::to_owned),
            progress: Progress::new(collection, rows)?,
            endpoint: format!(
                "https://api.iatistandard.org/datastore/{}/select",
                collection.path()
            ),
        })
    }
    pub fn progress(&self) -> &Progress {
        &self.progress
    }
    pub async fn next_page<T>(
        &mut self,
        receive: impl FnOnce(Page) -> Result<T>,
    ) -> Result<Option<T>> {
        self.next_page_async(|page| std::future::ready(receive(page)))
            .await
    }
    /// The caller may enrich, inspect or reject a page asynchronously.
    /// Cancellation and callback errors leave the checkpoint unchanged.
    pub async fn next_page_async<T, F: std::future::Future<Output = Result<T>>>(
        &mut self,
        receive: impl FnOnce(Page) -> F,
    ) -> Result<Option<T>> {
        if self.progress.complete() {
            return Ok(None);
        }
        let mut tries = 0;
        loop {
            let mut delay = 1 << tries;
            match self.request(&mut delay).await {
                Ok(bytes) => {
                    let mut staged = self.progress.clone();
                    let page = staged.accept(&bytes, Ok)?;
                    let result = receive(page).await?;
                    self.progress = staged;
                    return Ok(Some(result));
                }
                Err(E::Network | E::Http(408 | 429 | 500 | 502 | 503 | 504))
                    if tries < 2 && delay <= 15 =>
                {
                    tries += 1;
                    tokio::time::sleep(Duration::from_secs(delay)).await;
                }
                Err(e) => return Err(e),
            }
        }
    }
    async fn request(&self, delay: &mut u64) -> Result<Vec<u8>> {
        let mut request = self
            .client
            .get(&self.endpoint)
            .header("Ocp-Apim-Subscription-Key", self.key.clone())
            .header("Accept", "application/json")
            .header("Accept-Encoding", "identity")
            .query(&[
                ("q", self.query.as_str()),
                ("fl", self.progress.collection.fields()),
                ("wt", "json"),
                ("sort", "id asc"),
                ("rows", &self.progress.size.to_string()),
                ("start", &self.progress.offset.to_string()),
            ]);
        if let Some(f) = &self.filter {
            request = request.query(&[("fq", f)]);
        }
        let mut response = request.send().await.map_err(|_| E::Network)?;
        if response.status().as_u16() != 200 {
            if let Some(h) = response.headers().get("Retry-After") {
                *delay = h
                    .to_str()
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(u64::MAX);
            }
            return Err(E::Http(response.status().as_u16()));
        }
        if response
            .content_length()
            .is_some_and(|n| n > MAX_BODY as u64)
        {
            return Err(E::TooLarge);
        }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| E::Network)? {
            if chunk.len() > MAX_BODY - data.len() {
                return Err(E::TooLarge);
            }
            data.extend_from_slice(&chunk);
        }
        if data
            .windows(self.key.as_bytes().len())
            .any(|s| s == self.key.as_bytes())
        {
            return Err(E::Envelope);
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    #[tokio::test]
    async fn local_failure_modes() {
        assert!(Pager::new("bad\nkey", Collection::Activity, "*:*", None, 1).is_err());
        assert!(Pager::new("key", Collection::Activity, "*:*", Some("key"), 1).is_err());
        for (status, expected, count) in [
            (401, E::Http(401), 1),
            (403, E::Http(403), 1),
            (302, E::Http(302), 1),
            (429, E::Http(429), 3),
            (503, E::Http(503), 3),
            (200, E::TooLarge, 1),
            (408, E::Network, 3),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let mut p = Pager::new("test-secret", Collection::Activity, "*:*", None, 1).unwrap();
            p.client = Client::builder()
                .no_proxy()
                .redirect(redirect::Policy::none())
                .retry(reqwest::retry::never())
                .timeout(Duration::from_millis(250))
                .build()
                .unwrap();
            p.endpoint = format!("http://{}", listener.local_addr().unwrap());
            let server = std::thread::spawn(move || {
                let mut sockets = vec![];
                for _ in 0..count {
                    let (mut s, _) = listener.accept().unwrap();
                    let mut b = [0; 2048];
                    let n = s.read(&mut b).unwrap();
                    let req = String::from_utf8_lossy(&b[..n]);
                    assert!(!req.lines().next().unwrap().contains("test-secret"));
                    assert!(
                        req.to_lowercase()
                            .contains("ocp-apim-subscription-key: test-secret")
                    );
                    if status == 408 {
                        sockets.push(s);
                        continue;
                    }
                    write!(s,"HTTP/1.1 {status} Mock\r\nRetry-After: 0\r\nLocation: /redirect\r\nConnection: close\r\nContent-Length: 17000000\r\n\r\n").unwrap();
                }
                if status == 408 {
                    std::thread::sleep(Duration::from_millis(300));
                }
            });
            assert_eq!(p.next_page(|_| Ok(())).await, Err(expected));
            assert_eq!(p.progress.offset(), 0);
            server.join().unwrap();
        }
    }
}

#[cfg(test)]
#[tokio::test]
async fn async_receiver_owns_checkpoint() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut pager = Pager::new("sample-key", Collection::Budget, "*:*", None, 1).unwrap();
    pager.endpoint = format!("http://{}", listener.local_addr().unwrap());
    pager.client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let server = std::thread::spawn(move || {
        for _ in 0..2 {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0; 4096];
            let n = s.read(&mut buf).unwrap();
            let first = std::str::from_utf8(&buf[..n])
                .unwrap()
                .lines()
                .next()
                .unwrap();
            assert!(
                first.contains("start=0")
                    && first.contains("iati_activities_document_id")
                    && !first.contains("validat")
            );
            let body = r#"{"responseHeader":{"status":0},"response":{"numFound":1,"numFoundExact":true,"start":0,"docs":[{"id":"s","iati_identifier":"x","budget_value":[1.5]}]}}"#;
            write!(
                s,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap()
        }
    });
    assert_eq!(
        pager
            .next_page_async(|_| async {
                tokio::task::yield_now().await;
                Err::<(), _>(E::Unresolved)
            })
            .await,
        Err(E::Unresolved)
    );
    assert_eq!(pager.progress().offset(), 0);
    let page = pager.next_page(Ok).await.unwrap().unwrap();
    assert!(page.rows[0].document_id.is_none() && pager.progress().complete());
    server.join().unwrap()
}
