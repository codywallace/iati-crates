// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use super::*;
use crate::archive::Hashing;
use reqwest::{Url, header};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::{NamedTempFile, TempPath};
use tokio::{io::AsyncWriteExt, task::JoinSet};

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: Url,
    pub concurrency: usize,
    /// Maximum bytes per active file write. No queue of bodies is retained.
    pub write_buffer: usize,
    pub retries: u32,
    pub limits: Limits,
}
impl Client {
    pub fn new() -> Result<Self> {
        Self::at("https://bulk-data.iatistandard.org/")
    }
    /// An explicit trusted mirror, including a loopback origin for offline fixtures.
    pub fn at(base: &str) -> Result<Self> {
        let base = Url::parse(base).map_err(|_| invalid("base URL"))?;
        if base.scheme() != "https"
            && !(base.scheme() == "http"
                && matches!(base.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")))
        {
            return Err(invalid("HTTPS required"));
        }
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60))
            .timeout(Duration::from_secs(1200))
            .build()?;
        Ok(Self {
            http,
            base,
            concurrency: 4,
            write_buffer: 64 << 10,
            retries: 3,
            limits: Limits::default(),
        })
    }
    fn url(&self, p: &str) -> Result<Url> {
        let url = self.base.join(p).map_err(|_| invalid("URL"))?;
        if url.origin() != self.base.origin()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(invalid("foreign download origin"));
        }
        Ok(url)
    }
    async fn fetch(
        &self,
        url: Url,
        dir: &Path,
        limit: u64,
        etag: Option<&str>,
    ) -> Result<TempPath> {
        if self.write_buffer == 0 {
            return Err(invalid("zero write buffer"));
        }
        let mut attempt = 0;
        loop {
            let mut req = self.http.get(url.clone());
            if let Some(tag) = etag {
                req = req.header(header::IF_MATCH, tag);
            }
            let mut wait = Duration::from_millis(150 * (1 << attempt.min(6)));
            let response = req.send().await;
            if let Ok(resp) = &response {
                let status = resp.status();
                if !(status.is_server_error() || status.as_u16() == 429 || status.as_u16() == 200) {
                    return Err(invalid(format!("unexpected HTTP {status}")));
                }
                if let Some(secs) = resp
                    .headers()
                    .get(header::RETRY_AFTER)
                    .and_then(|h| h.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    if secs > 60 {
                        return Err(invalid("Retry-After exceeds budget"));
                    }
                    wait = Duration::from_secs(secs);
                }
            }
            let transfer = async {
                let mut r = response?.error_for_status()?;
                if let Some(want) = etag
                    && r.headers()
                        .get(header::ETAG)
                        .is_some_and(|v| v.as_bytes() != want.as_bytes())
                {
                    return Err(invalid("ETag changed"));
                }
                let len = r.content_length();
                if len.is_some_and(|n| n > limit) {
                    return Err(Error::Limit("body"));
                }
                let (file, temp) = NamedTempFile::new_in(dir)?.into_parts();
                let mut sink = tokio::fs::File::from_std(file);
                sink.set_max_buf_size(self.write_buffer);
                let mut n = 0;
                while let Some(chunk) = r.chunk().await? {
                    n += chunk.len() as u64;
                    if n > limit {
                        return Err(Error::Limit("body"));
                    }
                    for block in chunk.chunks(self.write_buffer) {
                        sink.write_all(block).await?;
                    }
                }
                if len.is_some_and(|want| n != want) {
                    return Err(Error::Incomplete);
                }
                sink.flush().await?;
                sink.sync_all().await?;
                Ok(temp)
            }
            .await;
            match transfer {
                Err(Error::Http(_) | Error::Incomplete) if attempt < self.retries => {
                    let jitter = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .subsec_nanos()
                        % 50;
                    tokio::time::sleep(wait + Duration::from_millis(jitter.into())).await;
                    attempt += 1
                }
                other => return other,
            }
        }
    }
    pub async fn index(&self) -> Result<Index> {
        let dir = tempfile::tempdir()?;
        let path = self
            .fetch(
                self.url("datasets-full")?,
                dir.path(),
                self.limits.index,
                None,
            )
            .await?;
        Index::parse(&tokio::fs::read(&path).await?)
    }
    pub async fn download_archive(&self, dir: impl AsRef<Path>) -> Result<Snapshot> {
        let dir = dir.as_ref();
        tokio::fs::create_dir_all(dir).await?;
        let temp = self
            .fetch(self.url("iati-data.zip")?, dir, self.limits.archive, None)
            .await?;
        let path = temp.to_path_buf();
        let limits = self.limits;
        let audit = tokio::task::spawn_blocking(move || {
            let mut archive = Snapshot::open(path)?;
            archive.limits = limits;
            archive.verify()
        })
        .await??;
        audit.require_complete(Scope::Cached)?;
        let hash = audit.archive_sha256.ok_or(Error::Incomplete)?;
        let dest = dir.join(format!("{hash}.zip"));
        temp.persist(&dest).map_err(|e| e.error)?;
        Ok(Snapshot { path: dest, limits })
    }
    async fn one(&self, d: &Dataset, dir: PathBuf) -> Result<Outcome> {
        let c = &d.last_known_good_dataset;
        let Some(u) = c.xml() else {
            return Ok(Outcome::new(d, Status::Unavailable));
        };
        let digest = c.hash.as_ref().ok_or(Error::Incomplete)?;
        // A fixed hex filename, never a publisher-supplied path.
        let dest = dir.join(format!("{}-{digest}.xml", hex(d.id.as_bytes())));
        if dest.is_file() {
            let old = verify_file(d, dest.clone(), self.limits.file, Status::Reused).await?;
            if old.status == Status::Reused {
                return Ok(old);
            }
        }
        let temp = self
            .fetch(
                self.url(u)?,
                &dir,
                self.limits.file,
                c.cached_dataset_xml_etag.as_deref(),
            )
            .await?;
        let out = verify_file(d, temp.to_path_buf(), self.limits.file, Status::Downloaded).await?;
        if out.status == Status::Downloaded {
            temp.persist(dest).map_err(|e| e.error)?;
        }
        Ok(out)
    }
    /// Pass an empty selection for all cached datasets. Completed, verified
    /// objects are checkpoints and are rehashed before reuse.
    pub async fn sync(&self, index: &Index, dir: impl AsRef<Path>, ids: &[&str]) -> Result<Audit> {
        if self.concurrency == 0 || self.write_buffer == 0 {
            return Err(invalid("zero concurrency or write buffer"));
        }
        let dir = dir.as_ref();
        tokio::fs::create_dir_all(dir).await?;
        let wanted: BTreeSet<_> = ids.iter().copied().collect();
        if !wanted.is_empty()
            && index
                .datasets
                .iter()
                .filter(|d| wanted.contains(d.id.as_str()))
                .count()
                != wanted.len()
        {
            return Err(invalid("unknown dataset selection"));
        }
        let mut jobs = JoinSet::new();
        let mut audit = Audit {
            index_sha256: index.digest.clone(),
            index_created: index.index_created.clone(),
            ..Default::default()
        };
        for d in &index.datasets {
            if !wanted.is_empty() && !wanted.contains(d.id.as_str()) {
                audit.outcomes.push(Outcome::new(d, Status::Excluded));
                continue;
            }
            if jobs.len() >= self.concurrency
                && let Some(r) = jobs.join_next().await
            {
                audit.outcomes.push(r?);
            }
            let (client, d, path) = (self.clone(), d.clone(), dir.to_path_buf());
            jobs.spawn(async move {
                match client.one(&d, path).await {
                    Ok(out) => out,
                    Err(e) => Outcome::new(&d, Status::Failed(e.to_string())),
                }
            });
        }
        while let Some(r) = jobs.join_next().await {
            audit.outcomes.push(r?)
        }
        audit.outcomes.sort_by(|a, b| a.id.cmp(&b.id));
        let (mut f, tmp) = NamedTempFile::new_in(dir)?.into_parts();
        serde_json::to_writer(&mut f, &audit)?;
        f.sync_all()?;
        tmp.persist(dir.join(format!("{}.json", audit.digest()?)))
            .map_err(|e| e.error)?;
        Ok(audit)
    }
}
async fn verify_file(d: &Dataset, path: PathBuf, limit: u64, status: Status) -> Result<Outcome> {
    let d = d.clone();
    tokio::task::spawn_blocking(move || {
        let f = std::fs::File::open(path)?;
        if f.metadata()?.len() > limit {
            return Err(Error::Limit("file"));
        }
        let mut digest = Hashing::new(f);
        io::copy(&mut digest, &mut io::sink())?;
        let mut out = Outcome::new(&d, Status::Mismatch);
        digest.finish(&d, &mut out, status);
        Ok(out)
    })
    .await?
}
