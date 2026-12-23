// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use super::*;
use quick_xml::{Reader, events::Event};
use sha1::Sha1;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
use zip::ZipArchive;
#[derive(Clone, Copy)]
pub struct Limits {
    pub members: usize,
    pub file: u64,
    pub index: u64,
    pub expanded: u64,
    pub archive: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            members: 65_534,
            file: 512 << 20,
            index: 128 << 20,
            expanded: 32 << 30,
            archive: 3 << 30,
        }
    }
}
pub struct Snapshot {
    pub(crate) path: PathBuf,
    pub limits: Limits,
}
type Archive = ZipArchive<BufReader<File>>;
fn index_file(z: &mut Archive, name: &str, max: u64) -> Result<Vec<u8>> {
    let f = z.by_name(name)?;
    let declared = f.size();
    if declared > max {
        return Err(Error::Limit("index bytes"));
    }
    let mut bytes = Vec::with_capacity(declared.min(1 << 20) as usize);
    f.take(declared.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != declared {
        return Err(invalid("index size mismatch"));
    }
    Ok(bytes)
}
// The BDS profile uses a single classic ZIP directory. Check its count before
// allocating the ZIP reader. Some readers coalesce identically named entries.
fn directory_count(f: &mut File, size: u64) -> Result<usize> {
    let n = size.min(65557) as usize;
    f.seek(SeekFrom::End(-(n as i64)))?;
    let mut buf = vec![0; n];
    f.read_exact(&mut buf)?;
    let p = buf
        .windows(4)
        .rposition(|s| s == b"PK\x05\x06")
        .ok_or_else(|| invalid("missing ZIP footer"))?;
    let end = &buf[p..];
    if end.len() < 22
        || end[4..8] != [0; 4]
        || end[8..10] != end[10..12]
        || end.len() != 22 + u16::from_le_bytes([end[20], end[21]]) as usize
    {
        return Err(invalid("unsupported ZIP footer"));
    }
    let count = u16::from_le_bytes([end[10], end[11]]);
    if count == u16::MAX || (p >= 20 && &buf[p - 20..p - 16] == b"PK\x06\x07") {
        return Err(invalid("ZIP64 is outside the classic archive profile"));
    }
    Ok(count as usize)
}
impl Snapshot {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        File::open(path)?;
        Ok(Self {
            path: path.into(),
            limits: Limits::default(),
        })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn verify(&self) -> Result<Audit> {
        self.verify_with(|_, _| Ok(()))
    }
    /// Treat callback work as provisional until the corresponding outcome is Verified.
    pub fn verify_with(
        &self,
        mut inspect: impl FnMut(&Dataset, &mut dyn Read) -> io::Result<()>,
    ) -> Result<Audit> {
        let lim = self.limits;
        let mut f = File::open(&self.path)?;
        let size = f.metadata()?.len();
        if size > lim.archive {
            return Err(Error::Limit("archive"));
        }
        let count = directory_count(&mut f, size)?;
        if count > lim.members {
            return Err(Error::Limit("members"));
        }
        f.rewind()?;
        let mut hash = Sha256::new();
        io::copy(&mut f, &mut hash)?;
        f.rewind()?;
        let mut z = ZipArchive::new(BufReader::new(f))?;
        if z.len() != count || z.has_overlapping_files()? {
            return Err(invalid("duplicate or overlapping entries"));
        }
        let mut bytes = 0u64;
        let mut members = BTreeMap::new();
        for i in 0..z.len() {
            let entry = z.by_index(i)?;
            // A name the reader cannot decode refuses the archive.
            let n = entry.name()?;
            if entry.enclosed_name().is_none()
                || n.contains('\\')
                || n.trim_end_matches('/')
                    .split('/')
                    .any(|p| matches!(p, "." | ".." | ""))
                || entry.is_symlink()
                || !n.starts_with("iati-data/")
            {
                return Err(invalid(format!("unsafe path {n}")));
            }
            if entry.is_dir() {
                if entry.size() != 0 {
                    return Err(invalid("directory contains data"));
                }
                continue;
            }
            bytes = bytes
                .checked_add(entry.size())
                .ok_or(Error::Limit("expanded bytes"))?;
            if entry.size() > lim.file || bytes > lim.expanded {
                return Err(Error::Limit("expanded bytes"));
            }
            members.insert(n.to_string(), i);
        }
        let full = "iati-data/datasets-full.json";
        let mini = "iati-data/datasets-minimal.json";
        let org = "iati-data/reporting-orgs.json";
        let index = Index::parse(&index_file(&mut z, full, lim.index)?)?;
        if members.remove(mini).is_some() {
            let minimal = Index::parse(&index_file(&mut z, mini, lim.index)?)?;
            #[derive(PartialEq)]
            struct Registration<'a> {
                publisher: &'a str,
                path: String,
                hash: Option<&'a str>,
                url: Option<&'a str>,
            }
            fn summary(ix: &Index) -> BTreeMap<&str, Registration<'_>> {
                ix.datasets
                    .iter()
                    .map(|d| {
                        (
                            d.id.as_str(),
                            Registration {
                                publisher: &d.reporting_org_id,
                                path: d.member(),
                                hash: d.last_known_good_dataset.hash.as_deref(),
                                url: d.last_known_good_dataset.xml(),
                            },
                        )
                    })
                    .collect()
            }
            if summary(&index) != summary(&minimal)
                || index.index_created_unix_timestamp != minimal.index_created_unix_timestamp
            {
                return Err(invalid("index mismatch"));
            }
        }
        if members.remove(org).is_some() {
            #[derive(Deserialize)]
            struct Publisher {
                id: String,
                short_name: String,
            }
            #[derive(Deserialize)]
            struct Publishers {
                index_created_unix_timestamp: i64,
                reporting_orgs: Vec<Publisher>,
            }
            let orgs: Publishers = serde_json::from_slice(&index_file(&mut z, org, lim.index)?)?;
            let by_id: BTreeMap<_, _> = orgs
                .reporting_orgs
                .iter()
                .map(|p| (&p.id, &p.short_name))
                .collect();
            if orgs.index_created_unix_timestamp != index.index_created_unix_timestamp
                || by_id.len() != orgs.reporting_orgs.len()
                || index
                    .datasets
                    .iter()
                    .any(|d| by_id.get(&d.reporting_org_id) != Some(&&d.reporting_org_short_name))
            {
                return Err(invalid("reporting organisation index mismatch"));
            }
        }
        members.remove(full);
        let mut audit = Audit {
            archive_sha256: Some(format!("{:x}", hash.finalize())),
            index_sha256: index.digest,
            index_created: index.index_created,
            members: count,
            ..Default::default()
        };
        for d in &index.datasets {
            let mut out = Outcome::new(d, Status::Unavailable);
            if d.last_known_good_dataset.xml().is_some() {
                out.status = Status::Mismatch;
                if let Some(id) = members.remove(&out.member) {
                    let file = z.by_index(id)?;
                    let declared = file.size();
                    let mut r = Hashing::new(file.take(declared.saturating_add(1)));
                    let read_result = inspect(d, &mut r)
                        .and_then(|_| io::copy(&mut r, &mut io::sink()).map(|_| ()));
                    if let Err(err) = read_result {
                        out.status = Status::Failed(err.to_string())
                    } else if r.size == declared {
                        r.finish(d, &mut out, Status::Verified)
                    }
                }
            }
            audit.outcomes.push(out);
        }
        audit.unexpected = members.into_keys().collect();
        Ok(audit)
    }
}
pub(crate) struct Hashing<R> {
    inner: R,
    prefix: Vec<u8>,
    one: Sha1,
    two: Sha256,
    size: u64,
}
impl<R: Read> Read for Hashing<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        let bytes = &buf[..n];
        self.one.update(bytes);
        self.two.update(bytes);
        self.size += n as u64;
        self.prefix
            .extend_from_slice(&bytes[..n.min(65536 - self.prefix.len())]);
        Ok(n)
    }
}
impl<R> Hashing<R> {
    pub(crate) fn new(inner: R) -> Self {
        Self {
            inner,
            prefix: vec![],
            one: Sha1::new(),
            two: Sha256::new(),
            size: 0,
        }
    }
    pub(crate) fn finish(self, d: &Dataset, out: &mut Outcome, success: Status) {
        out.bytes = self.size;
        out.sha256 = Some(format!("{:x}", self.two.finalize()));
        let digest = format!("{:x}", self.one.finalize());
        let cache = &d.last_known_good_dataset;
        out.status = if cache
            .hash
            .as_ref()
            .is_some_and(|h| h.eq_ignore_ascii_case(&digest))
            && cache.content_length.is_none_or(|n| n == self.size)
        {
            success
        } else {
            Status::Mismatch
        };
        // Sniff only a bounded prefix. Hash and deliver the original bytes.
        // A trailing partial surrogate need not invalidate an earlier root tag.
        let decoded;
        let prefix = match self.prefix.as_slice() {
            [first, second, rest @ ..]
                if matches!((*first, *second), (0xfe, 0xff) | (0xff, 0xfe)) =>
            {
                let units = rest.as_chunks::<2>().0.iter().map(|b| {
                    if *first == 0xfe {
                        u16::from_be_bytes(*b)
                    } else {
                        u16::from_le_bytes(*b)
                    }
                });
                decoded = char::decode_utf16(units)
                    .map_while(std::result::Result::ok)
                    .collect::<String>();
                decoded.as_bytes()
            }
            [b'<', 0, ..] | [0, b'<', ..] => {
                out.root = Some("unsupported-encoding".into());
                return;
            }
            other => other,
        };
        let mut reader = Reader::from_reader(prefix);
        loop {
            match reader.read_event() {
                Ok(Event::Start(e) | Event::Empty(e)) => {
                    out.root = Some(String::from_utf8_lossy(e.name().as_ref()).into_owned());
                    out.version = e.try_get_attribute("version").ok().flatten().and_then(|v| {
                        v.decode_and_unescape_value(reader.decoder())
                            .ok()
                            .map(|s| s.into_owned())
                    });
                    break;
                }
                Err(_) | Ok(Event::Eof) => break,
                _ => {}
            }
        }
    }
}

impl Dataset {
    /// Audit an existing local copy against this manifest, retaining the exact-byte
    /// digests and the separately published service revision.
    pub fn verify_local(&self, reader: impl Read, limit: u64) -> Result<Outcome> {
        let mut stream = Hashing::new(reader.take(limit.saturating_add(1)));
        io::copy(&mut stream, &mut io::sink())?;
        if stream.size > limit {
            return Err(Error::Limit("local dataset"));
        }
        let mut out = Outcome::new(self, Status::Mismatch);
        stream.finish(self, &mut out, Status::Verified);
        Ok(out)
    }
}

impl Outcome {
    /// Stream a previously audited file to a reader. Only commit callback
    /// effects after this returns successfully. Detect replacement and suffixes.
    pub fn read_verified<T>(
        &self,
        reader: impl Read,
        visit: impl FnOnce(&mut dyn Read) -> T,
    ) -> Result<T> {
        if !matches!(
            self.status,
            Status::Verified | Status::Reused | Status::Downloaded
        ) {
            return Err(Error::Incomplete);
        }
        let mut stream = Hashing::new(reader.take(self.bytes.saturating_add(1)));
        let value = visit(&mut stream);
        io::copy(&mut stream, &mut io::sink())?;
        if stream.size != self.bytes
            || self.sha256.as_deref() != Some(&format!("{:x}", stream.two.finalize()))
            || !self.published_sha1.as_ref().is_some_and(|sha| {
                sha.eq_ignore_ascii_case(&format!("{:x}", stream.one.finalize()))
            })
        {
            return Err(invalid("changed dataset"));
        }
        Ok(value)
    }
}
