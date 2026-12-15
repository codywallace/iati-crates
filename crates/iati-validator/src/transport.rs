// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Optional asynchronous HTTPS client. Only a report session may opt into GET retries.
use crate::{Detail, Error, MAX_BYTES, Reports, Result, Selector, Session, Source};
#[cfg(feature = "submit")]
use reqwest::header::CONTENT_TYPE;
use reqwest::{
    Client as Http, Request, RequestBuilder,
    header::{ACCEPT, HeaderValue, RETRY_AFTER},
};
use std::time::Duration;

const GET: &str = "https://api.iatistandard.org/validator/report";
#[cfg(feature = "submit")]
const POST: &str = "https://api.iatistandard.org/validator/validate";
const HEADER: &str = "Ocp-Apim-Subscription-Key";

/// HTTP bounds. Concurrency is one by default. Every GET attempt consumes
/// a session lookup. Throttling stops new work, including retries.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub concurrency: usize,
    pub retries: u8,
    pub timeout: Duration,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            concurrency: 1,
            retries: 0,
            timeout: Duration::from_secs(45),
        }
    }
}
/// Keep credentials private and reusable. The host, paths and redirect policy are fixed.
/// The client has no Debug implementation.
#[derive(Clone)]
pub struct Client {
    http: Http,
    key: HeaderValue,
    options: Options,
    #[cfg(test)]
    endpoint: String,
}

fn classify(status: u16, body: &[u8], after: Option<u64>) -> Error {
    match status {
        204 => Error::Pending,
        300..=399 => Error::Redirect,
        401 => Error::Unauthorized,
        403 => Error::Forbidden,
        404 => {
            #[derive(serde::Deserialize)]
            struct Problem {
                client_error: String,
            }
            match serde_json::from_slice::<Problem>(body)
                .ok()
                .map(|s| s.client_error)
                .as_deref()
            {
                Some(
                    "The requested report has not yet been generated - please try again later.",
                ) => Error::Pending,
                Some("The requested report does not exist.") => Error::NotFound,
                _ => Error::Unknown404,
            }
        }
        408 | 504 => Error::Timeout,
        429 => Error::Throttled {
            retry_after_seconds: after,
        },
        400..=499 => Error::BadRequest(status),
        500..=599 => Error::Server(status),
        _ => Error::UnexpectedStatus(status),
    }
}
fn failure(e: reqwest::Error) -> Error {
    if e.is_timeout() {
        Error::Timeout
    } else {
        Error::Transport
    }
}
fn check_size(current: usize, additional: u64) -> Result<()> {
    if additional > MAX_BYTES.saturating_sub(current) as u64 {
        Err(Error::TooLarge)
    } else {
        Ok(())
    }
}

impl Client {
    pub fn new(subscription_key: &str) -> Result<Self> {
        Self::with_options(subscription_key, Options::default())
    }
    pub fn with_options(subscription_key: &str, options: Options) -> Result<Self> {
        if !(1..=16).contains(&options.concurrency)
            || options.retries > 3
            || options.timeout.is_zero()
            || options.timeout > Duration::from_secs(300)
        {
            return Err(Error::InvalidOptions);
        }
        if subscription_key.is_empty()
            || subscription_key.len() > 4096
            || !subscription_key.bytes().all(|c| c.is_ascii_graphic())
        {
            return Err(Error::InvalidKey);
        }
        let mut key = HeaderValue::from_str(subscription_key).map_err(|_| Error::InvalidKey)?;
        key.set_sensitive(true);
        let http = Http::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(10))
            .timeout(options.timeout)
            .user_agent(concat!("iati-validator/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| Error::Client)?;
        Ok(Self {
            http,
            key,
            options,
            #[cfg(test)]
            endpoint: GET.into(),
        })
    }
    fn prepare(&self, builder: RequestBuilder) -> Result<Request> {
        builder
            .header(HEADER, self.key.clone())
            .header(ACCEPT, "application/json")
            .build()
            .map_err(|_| Error::Client)
    }
    fn request(&self, selector: Selector<'_>, detail: Detail) -> Result<Request> {
        let (k, v) = selector.parameter()?;
        if v.as_bytes()
            .windows(self.key.as_bytes().len())
            .any(|w| w == self.key.as_bytes())
        {
            return Err(Error::InvalidSelector);
        }
        if k == "url" {
            let u = reqwest::Url::parse(v).map_err(|_| Error::InvalidSelector)?;
            if !matches!(u.scheme(), "http" | "https")
                || !u.username().is_empty()
                || u.password().is_some()
                || u.fragment().is_some()
            {
                return Err(Error::InvalidSelector);
            }
        }
        let flag = if detail == Detail::Full {
            "true"
        } else {
            "false"
        };
        #[cfg(test)]
        let endpoint = &self.endpoint;
        #[cfg(not(test))]
        let endpoint = GET;
        self.prepare(
            self.http
                .get(endpoint)
                .query(&[(k, v), ("showerrors", flag)]),
        )
    }
    async fn execute(&self, request: Request) -> Result<(u16, Vec<u8>)> {
        let mut response = self.http.execute(request).await.map_err(failure)?;
        let code = response.status().as_u16();
        let delay = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|h| h.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());
        if !matches!(code, 200 | 400 | 404 | 422) {
            return Err(classify(code, &[], delay));
        }
        check_size(0, response.content_length().unwrap_or_default())?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(failure)? {
            check_size(bytes.len(), chunk.len() as u64)?;
            bytes.extend_from_slice(&chunk);
        }
        if bytes
            .windows(self.key.as_bytes().len())
            .any(|w| w == self.key.as_bytes())
        {
            return Err(Error::Malformed);
        }
        Ok((code, bytes))
    }
    /// One GET, by registry ID, hash, name or public URL.
    pub async fn get(&self, selector: Selector<'_>, detail: Detail) -> Result<crate::Evidence> {
        let (code, bytes) = self.execute(self.request(selector, detail)?).await?;
        if code != 200 {
            return Err(classify(code, &bytes, None));
        }
        let mut ev = crate::Evidence::parse(&bytes)?;
        ev.origin = crate::Origin::Gateway;
        crate::query::check(ev, selector, detail)
    }
    pub fn session(self, detail: Detail, budget: crate::LookupBudget) -> Session<Self> {
        Session::new(self, detail, budget)
    }
}

impl Reports for Session<Client> {
    async fn prepare(&mut self, sources: &[Source<'_>]) {
        use std::collections::HashSet;
        let mut pending = HashSet::new();
        let mut queue = std::collections::VecDeque::new();
        for &src in sources {
            let Ok(key) = src.key() else { continue };
            if self.cached(&key).is_some() || pending.contains(&key) {
                self.stats.cache_hits += 1;
            } else if pending.len() < self.budget.max_lookups.saturating_sub(self.stats.lookups) {
                pending.insert(key.clone());
                queue.push_back((key, 0u8));
            }
        }
        let mut jobs = tokio::task::JoinSet::new();
        let opts = self.provider.options;
        loop {
            while jobs.len() < opts.concurrency && self.allowed().is_ok() {
                let Some((key, retry)) = queue.pop_front() else {
                    break;
                };
                self.stats.lookups += 1;
                let client = self.provider.clone();
                let detail = self.detail;
                jobs.spawn(async move {
                    let found = client.get(Selector::Id(&key.0), detail).await;
                    (key, retry, found)
                });
            }
            let Some(job) = jobs.join_next().await else {
                break;
            };
            let Ok((key, retry, found)) = job else {
                self.stop = Some(Error::Transport);
                continue;
            };
            if retry < opts.retries
                && matches!(
                    found,
                    Err(Error::Server(500 | 502 | 503) | Error::Transport | Error::Timeout)
                )
                && self.allowed().is_ok()
            {
                tokio::time::sleep(Duration::from_millis(200 << retry)).await;
                queue.push_front((key, retry + 1));
            } else {
                let _ = self.store(key, found);
            }
        }
    }
    fn resolve(&self, s: Source<'_>) -> Result<crate::Assessment> {
        self.cached_assessment(s)
    }
}

/// An ad hoc result is not a published-file receipt.
#[cfg(feature = "submit")]
pub struct Submission {
    pub status: u16,
    pub report: crate::Report,
    pub xml_sha256: [u8; 32],
    pub response_sha256: [u8; 32],
}
#[cfg(feature = "submit")]
impl Client {
    fn post_request(&self, xml: &[u8], details: bool) -> Result<Request> {
        if xml.is_empty() {
            return Err(Error::InvalidXmlInput);
        }
        if xml.len() > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        self.prepare(
            self.http
                .post(POST)
                .query(&[
                    ("group", "true"),
                    ("details", if details { "true" } else { "false" }),
                ])
                .header(CONTENT_TYPE, "application/xml")
                .body(xml.to_vec()),
        )
    }
    /// Explicitly send these original XML bytes to IATI. Never called by query enrichment.
    /// Opt in to the submit feature only for data you are authorised to share.
    pub async fn submit_xml(&self, xml: &[u8], details: bool) -> Result<Submission> {
        let (code, body) = self.execute(self.post_request(xml, details)?).await?;
        submission(code, xml, &body)
    }
}
#[cfg(feature = "submit")]
fn submission(status: u16, xml: &[u8], body: &[u8]) -> Result<Submission> {
    use sha2::{Digest, Sha256};
    if !matches!(status, 200 | 400 | 422) {
        return Err(classify(status, body, None));
    }
    let report = crate::Report::parse(body).map_err(|e| {
        if status == 200 || e == Error::TooLarge {
            e
        } else {
            Error::BadRequest(status)
        }
    })?;
    if report.detail() != Detail::Full {
        return Err(Error::SummaryOnly);
    }
    if status != 200 && (report.valid || report.summary.critical == 0) {
        return Err(Error::BadRequest(status));
    }
    Ok(Submission {
        status,
        report,
        xml_sha256: Sha256::digest(xml).into(),
        response_sha256: Sha256::digest(body).into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn get_is_fixed_encoded_and_sensitive() {
        let client = Client::new("fixture-sensitive").unwrap();
        for (selector, k, s) in [
            (Selector::Id("a"), "id", "a"),
            (
                Selector::Name("two&showerrors=true"),
                "name",
                "two&showerrors=true",
            ),
            (Selector::Hash("abc"), "hash", "abc"),
            (
                Selector::Url("https://example.org/x?a=1&b=2"),
                "url",
                "https://example.org/x?a=1&b=2",
            ),
        ] {
            let r = client.request(selector, Detail::Summary).unwrap();
            assert_eq!(r.method(), reqwest::Method::GET);
            assert_eq!(r.url().as_str().split('?').next(), Some(GET));
            assert!(r.headers()[HEADER].is_sensitive());
            assert_eq!(
                r.url().query_pairs().collect::<Vec<_>>(),
                vec![(k.into(), s.into()), ("showerrors".into(), "false".into())]
            );
            assert!(!format!("{r:?}").contains("fixture-sensitive"));
            assert!(r.body().is_none());
        }
        assert!(
            client
                .request(Selector::Id("x"), Detail::Full)
                .unwrap()
                .url()
                .as_str()
                .ends_with("showerrors=true")
        );
        assert!(
            client
                .request(Selector::Url("https://a:b@example.org"), Detail::Full)
                .is_err()
        );
        for bad in ["", "a b", "abc\r\n", "☃"] {
            assert!(matches!(Client::new(bad), Err(Error::InvalidKey)));
        }
    }
    #[test]
    fn failures_are_not_verdicts() {
        for (code, exp) in [
            (204, Error::Pending),
            (401, Error::Unauthorized),
            (403, Error::Forbidden),
            (404, Error::Unknown404),
            (408, Error::Timeout),
            (422, Error::BadRequest(422)),
            (301, Error::Redirect),
            (307, Error::Redirect),
            (
                429,
                Error::Throttled {
                    retry_after_seconds: Some(75),
                },
            ),
            (503, Error::Server(503)),
            (206, Error::UnexpectedStatus(206)),
        ] {
            let e = classify(code, b"fixture-sensitive", Some(75));
            assert_eq!(e, exp);
            assert!(!e.to_string().contains("fixture-sensitive"));
        }
        assert_eq!(
            classify(
                404,
                br#"{"client_error":"The requested report does not exist."}"#,
                None
            ),
            Error::NotFound
        );
        assert_eq!(classify(404,br#"{"client_error":"The requested report has not yet been generated - please try again later."}"#,None),Error::Pending);
    }
    #[test]
    fn cap_survives_omitted_and_misleading_sizes() {
        assert!(check_size(0, 3).is_ok());
        assert_eq!(check_size(0, u64::MAX), Err(Error::TooLarge));
        assert_eq!(check_size(MAX_BYTES, 1), Err(Error::TooLarge));
    }
    #[cfg(feature = "submit")]
    #[test]
    fn post_is_explicit_and_can_return_non_200_findings() {
        let xml = b"<broken>";
        let c = Client::new("fixture-sensitive").unwrap();
        let r = c.post_request(xml, true).unwrap();
        assert_eq!(r.method(), reqwest::Method::POST);
        assert_eq!(
            r.url().as_str(),
            "https://api.iatistandard.org/validator/validate?group=true&details=true"
        );
        assert_eq!(r.headers()[CONTENT_TYPE], "application/xml");
        assert_eq!(r.body().unwrap().as_bytes().unwrap(), xml);
        assert!(r.headers()[HEADER].is_sensitive());
        assert!(c.post_request(b"", false).is_err());
        for code in [400, 422] {
            let sample = include_bytes!("../tests/data/critical.json");
            let v = submission(code, xml, sample).unwrap();
            assert_eq!(v.status, code);
            assert_eq!(v.report.status(), crate::Status::Critical);
            assert!(matches!(
                submission(code, xml, b"{}"),
                Err(Error::BadRequest(_))
            ));
            assert!(submission(code,xml,br#"{"valid":true,"summary":{"error":0,"warning":0,"critical":0},"errors":[],"fileType":"iati-activities","iatiVersion":"2.03"}"#).is_err());
        }
    }
}

#[cfg(test)]
mod loopback {
    use super::*;
    use crate::{LookupBudget, Origin, Status};
    use std::{
        io::{BufRead, BufReader, Write},
        net::{TcpListener, TcpStream},
        thread,
    };

    fn harness(opts: Options) -> (Client, TcpListener) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut c = Client::with_options("fixture-header-value", opts).unwrap();
        c.http = Http::builder()
            .no_proxy()
            .timeout(opts.timeout)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .unwrap();
        c.endpoint = format!("http://{}/validator/report", listener.local_addr().unwrap());
        (c, listener)
    }
    fn read(listener: &TcpListener) -> (TcpStream, String) {
        let (stream, _) = listener.accept().unwrap();
        let mut input = BufReader::new(&stream);
        let mut line = String::new();
        input.read_line(&mut line).unwrap();
        assert!(
            line.starts_with("GET /validator/report?id=")
                && line.ends_with("&showerrors=true HTTP/1.1\r\n")
        );
        assert!(!line.contains("fixture-header-value"));
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert!(input.read_line(&mut headers).unwrap() > 0)
        }
        assert!(
            headers
                .to_ascii_lowercase()
                .contains("ocp-apim-subscription-key: fixture-header-value")
        );
        (stream, line)
    }
    fn send(mut stream: TcpStream, status: u16, body: &str) {
        write!(stream,"HTTP/1.1 {status} mock\r\nRetry-After: 3\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap()
    }
    #[tokio::test]
    async fn concurrency_deduplication_and_limits() {
        let (client, listener) = harness(Options {
            concurrency: 2,
            timeout: Duration::from_secs(3),
            ..Default::default()
        });
        let server = thread::spawn(move || {
            let a = read(&listener);
            let b = read(&listener); // both outstanding before either response
            for (stream, req) in [a, b] {
                let id = if req.contains("id=first&") {
                    "first"
                } else {
                    "second"
                };
                send(
                    stream,
                    200,
                    &include_str!("../tests/data/published.json").replace("demo-id", id),
                );
            }
        });
        let mut session = client.session(
            Detail::Full,
            LookupBudget {
                max_lookups: 2,
                ..Default::default()
            },
        );
        let src = |id| Source::activity(id, "demo-hash", Some("XM-DEMO-01"));
        session
            .prepare(&[src("first"), src("first"), src("second"), src("third")])
            .await;
        server.join().unwrap();
        session.prepare(&[src("second")]).await;
        assert_eq!(
            (session.stats().lookups, session.stats().cache_hits),
            (2, 2)
        );
        for id in ["first", "second"] {
            let a = session.resolve(src(id)).unwrap();
            assert_eq!(a.evidence().origin(), Origin::Gateway);
            assert_eq!(a.evidence().status(), Status::Error);
        }
        assert!(matches!(
            session.resolve(src("third")),
            Err(Error::CallLimit)
        ));
    }
    #[tokio::test]
    async fn retries_count_toward_budget_and_throttling_stops_queue() {
        let (client, listener) = harness(Options {
            retries: 1,
            ..Default::default()
        });
        let server = thread::spawn(move || {
            for status in [500, 429] {
                let (stream, req) = read(&listener);
                assert!(req.contains("id=first&"));
                send(stream, status, "")
            }
        });
        let mut session = client.session(Detail::Full, Default::default());
        let a = Source::activity("first", "1", None);
        let b = Source::activity("second", "2", None);
        session.prepare(&[a, b]).await;
        session.prepare(&[b]).await;
        server.join().unwrap();
        assert_eq!(session.stats().lookups, 2);
        for s in [a, b] {
            assert!(matches!(
                session.resolve(s),
                Err(Error::Throttled {
                    retry_after_seconds: Some(3)
                })
            ))
        }
    }
    #[tokio::test]
    async fn disallow_key_as_selector_or_body() {
        let (client, listener) = harness(Default::default());
        assert!(matches!(
            client.request(Selector::Name("xfixture-header-value"), Detail::Full),
            Err(Error::InvalidSelector)
        ));
        let server = thread::spawn(move || {
            send(
                read(&listener).0,
                200,
                &include_str!("../tests/data/published.json")
                    .replace("demo-data", "fixture-header-value"),
            );
        });
        assert!(matches!(
            client.get(Selector::Id("demo-id"), Detail::Full).await,
            Err(Error::Malformed)
        ));
        server.join().unwrap();
    }
}
