// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Resolve files and directories into named publications, and read them.
use crate::{
    Error, Result, concise,
    manifest::{OMISSIONS, Omission},
};
use iati::{
    Activity,
    xml::{self, Options, ParseError, Record},
};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::BTreeMap,
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

/// One publication to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    /// Stable name used as the `dataset` key and the partition file name.
    pub dataset: String,
    pub path: PathBuf,
    /// The path as the user would recognise it, relative to the argument it came from.
    pub label: String,
}

/// Keep letters, digits, dots, dashes and underscores. Everything else becomes a dash,
/// so a name is safe as a file name on every platform.
pub fn dataset_name(stem: &str) -> Option<String> {
    let name: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches(['-', '.']).to_owned();
    (!name.is_empty() && name.len() <= 200).then_some(name)
}

fn walk(root: &Path, dir: &Path, found: &mut Vec<(PathBuf, String)>) -> Result<()> {
    let mut entries = std::fs::read_dir(dir)
        .map_err(Error::io(dir.display()))?
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(Error::io(dir.display()))?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let kind = entry.file_type().map_err(Error::io(path.display()))?;
        if kind.is_dir() {
            walk(root, &path, found)?;
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("xml"))
        {
            let label = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            found.push((path, label));
        }
    }
    Ok(())
}

/// Expand files and directories. A directory contributes every `.xml` file below it.
/// Names must be unique without regard to case, because they become file names.
pub fn resolve(paths: &[PathBuf], dataset: Option<&str>) -> Result<Vec<Input>> {
    let mut found = vec![];
    for path in paths {
        let meta = std::fs::metadata(path)
            .map_err(|e| Error::Usage(format!("cannot read {}: {e}", path.display())))?;
        if meta.is_dir() {
            let before = found.len();
            walk(path, path, &mut found)?;
            if found.len() == before {
                return Err(Error::Usage(format!(
                    "no .xml files under {}",
                    path.display()
                )));
            }
        } else {
            let label = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            found.push((path.clone(), label));
        }
    }
    if let Some(name) = dataset {
        if found.len() != 1 {
            return Err(Error::Usage(
                "--dataset names a single publication, but several inputs were given".into(),
            ));
        }
        if dataset_name(name).as_deref() != Some(name) {
            return Err(Error::Usage(format!(
                "--dataset {name:?} may use only letters, digits, dots, dashes and underscores"
            )));
        }
    }
    let mut seen = BTreeMap::new();
    let mut inputs = vec![];
    for (path, label) in found {
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned());
        let name = match dataset {
            Some(name) => name.to_owned(),
            None => stem.as_deref().and_then(dataset_name).ok_or_else(|| {
                Error::Usage(format!(
                    "cannot derive a dataset name from {label}. Rename the file or pass --dataset"
                ))
            })?,
        };
        if let Some(other) = seen.insert(name.to_ascii_lowercase(), label.clone()) {
            return Err(Error::Usage(format!(
                "{other} and {label} would both be dataset {name:?}. Rename one of them"
            )));
        }
        inputs.push(Input {
            dataset: name,
            path,
            label,
        });
    }
    inputs.sort_by(|a, b| a.dataset.cmp(&b.dataset));
    Ok(inputs)
}

/// SHA-256 and length of a file, read once in bounded memory.
pub fn fingerprint(path: &Path) -> std::io::Result<(String, u64)> {
    Opened::open(path)?.fingerprint()
}

/// A publication held open for one whole step.
///
/// The checksum and every parsing pass read through this one handle. A file that
/// is replaced by rename while the run is under way therefore cannot yield rows
/// that its checksum does not describe. One rewritten in place is noticed by its
/// length and modification time: see [`Opened::unchanged`].
pub struct Opened {
    file: File,
    stamp: (u64, Option<SystemTime>),
    failed: Cell<bool>,
}
impl Opened {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let file = File::open(path)?;
        let stamp = stamp(&file)?;
        Ok(Self {
            file,
            stamp,
            failed: Cell::new(false),
        })
    }
    /// A reader positioned at the first byte.
    pub fn rewound(&self) -> std::io::Result<Watched<'_>> {
        let mut file = &self.file;
        file.seek(SeekFrom::Start(0))
            .inspect_err(|_| self.failed.set(true))?;
        Ok(Watched {
            file,
            failed: &self.failed,
        })
    }
    /// SHA-256 and length, read once in bounded memory.
    pub fn fingerprint(&self) -> std::io::Result<(String, u64)> {
        let mut file = self.rewound()?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0u8; 1 << 20];
        let mut bytes = 0u64;
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
            bytes += n as u64;
        }
        Ok((format!("{:x}", hash.finalize()), bytes))
    }
    /// True when the file system failed during a pass. A parser reports such a
    /// failure as it would a fault in the document, so ask here before blaming the
    /// publication.
    pub fn failed(&self) -> bool {
        self.failed.get()
    }
    /// True while the file has the length and modification time it was opened with.
    /// Check it after the last pass, before trusting what the passes produced.
    pub fn unchanged(&self) -> bool {
        stamp(&self.file).is_ok_and(|now| now == self.stamp)
    }
    /// True when nothing but white space follows a byte offset. The handle is shared
    /// with a reader in mid-stream, so its position is put back afterwards.
    fn blank_after(&self, offset: u64) -> std::io::Result<bool> {
        let mut file = &self.file;
        let resume = file.stream_position()?;
        file.seek(SeekFrom::Start(offset))?;
        let mut rest = Vec::new();
        // A document that ends here has at most a few trailing bytes.
        let read = file.take(4096).read_to_end(&mut rest);
        file.seek(SeekFrom::Start(resume))?;
        read?;
        Ok(rest.len() < 4096 && rest.iter().all(u8::is_ascii_whitespace))
    }
}

fn stamp(file: &File) -> std::io::Result<(u64, Option<SystemTime>)> {
    let meta = file.metadata()?;
    Ok((meta.len(), meta.modified().ok()))
}

/// Reads an [`Opened`] publication and remembers a file system failure.
pub struct Watched<'a> {
    file: &'a File,
    failed: &'a Cell<bool>,
}
impl Read for Watched<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.file.read(buffer).inspect_err(|e| {
            if e.kind() != std::io::ErrorKind::Interrupted {
                self.failed.set(true);
            }
        })
    }
}

/// Hashes everything written through it, so an output needs no second read.
pub struct Hashing<W> {
    inner: W,
    hash: Sha256,
    bytes: u64,
}
impl<W> Hashing<W> {
    pub fn new(inner: W) -> Self {
        Self {
            inner,
            hash: Sha256::new(),
            bytes: 0,
        }
    }
    /// The writer, its SHA-256 and the number of bytes written.
    pub fn finish(self) -> (W, String, u64) {
        (
            self.inner,
            format!("{:x}", self.hash.finalize()),
            self.bytes,
        )
    }
}
impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(data)?;
        self.hash.update(&data[..n]);
        self.bytes += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// What a completely read publication contained.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub root: String,
    pub version: String,
    /// Activities handed to the visitor.
    pub activities: u64,
    pub organisations: u64,
    /// The one-based position of every record that was left out, in document order.
    pub omitted: Vec<u64>,
    /// Why, for the first [`OMISSIONS`] of them.
    pub reasons: Vec<Omission>,
}

/// How to read one publication.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// Refuse unknown transaction types and unresolved currencies.
    pub strict: bool,
    /// Leave out a record that cannot be accepted, and count it. Without this the
    /// first such record refuses its whole publication.
    pub recover: bool,
}

/// Stream every activity of one publication with sectors and recipients.
///
/// The visitor receives the one-based position of the activity among the records
/// of the publication. Records that were left out keep their positions, so a
/// position always locates one record in the source file. Any error, including
/// one near the end of a large file, fails the whole publication: the caller must
/// discard whatever it staged. `Ok` certifies a clean end of input.
///
/// A well-formed collection with no records is an empty publication unless
/// `strict` is set. Publishers issue them, and they contribute no rows.
pub fn read(
    source: &Opened,
    reading: Reading,
    mut each: impl FnMut(u64, &Activity) -> std::result::Result<(), String>,
) -> std::result::Result<Document, String> {
    let file = source.rewound().map_err(|e| format!("cannot read: {e}"))?;
    let options = Options {
        extended: true,
        legacy: true,
        strict: reading.strict,
        recover: reading.recover,
        // The caller names the publication, so the reader's location stays bare.
        source: String::new(),
        ..Default::default()
    };
    let mut records = xml::records(BufReader::with_capacity(1 << 18, file), options);
    let mut document = Document::default();
    let mut position = 0u64;
    let mut empty = false;
    while let Some(record) = records.next() {
        match record {
            Ok(Record::Activity(activity)) => {
                position += 1;
                document.activities += 1;
                each(position, &activity)?;
            }
            Ok(Record::Organisation(_)) => {
                position += 1;
                document.organisations += 1;
            }
            Ok(Record::Omitted(omitted)) => {
                position += 1;
                if omitted.ordinal as u64 != position {
                    return Err(format!(
                        "the reader lost count: record {position} was reported as {}",
                        omitted.ordinal
                    ));
                }
                document.omitted.push(position);
                if document.reasons.len() < OMISSIONS {
                    document.reasons.push(Omission {
                        ordinal: position,
                        identifier: omitted.identifier.clone(),
                        error: concise(omitted.error.to_string()),
                    });
                }
            }
            Err(ParseError::At {
                ref cause,
                ref path,
                offset,
                ..
            }) if !reading.strict
                && path.is_empty()
                && matches!(**cause, ParseError::Missing("record"))
                && !records.document().root.is_empty()
                && source.blank_after(offset).unwrap_or(false) =>
            {
                empty = true;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    let seen = records.document();
    // The reader says so itself when the document has ended. Counting records is
    // not enough: one cut short after its last whole record has them all.
    if !seen.ended && !empty {
        return Err("the document ended before its closing tag".into());
    }
    // The reader calls a document complete exactly when it left no record out.
    if seen.complete != document.omitted.is_empty() && !empty {
        return Err("the reader's record of omissions disagrees with its own".into());
    }
    document.root = seen.root.clone();
    document.version = seen.version.clone();
    Ok(document)
}

/// Run a job for every item on a bounded number of threads, keeping input order.
pub fn parallel<T: Sync, R: Send>(
    items: &[T],
    jobs: usize,
    job: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let mut results = Vec::with_capacity(items.len());
    parallel_each(items, jobs, job, |_, result| results.push(result));
    results
}

/// Run a job for every item on a bounded number of threads and hand each result to
/// `each` in input order, as soon as it and every earlier result are ready.
///
/// A caller that folds results as they arrive holds a few of them at a time, not
/// one for every input. `each` runs on a worker thread, one call at a time.
pub fn parallel_each<T: Sync, R: Send>(
    items: &[T],
    jobs: usize,
    job: impl Fn(&T) -> R + Sync,
    each: impl FnMut(usize, R) + Send,
) {
    use std::collections::BTreeMap;
    use std::sync::{Mutex, atomic::AtomicUsize, atomic::Ordering};
    let next = AtomicUsize::new(0);
    // The position to hand over next, results that finished ahead of it, and the receiver.
    let ready = Mutex::new((0usize, BTreeMap::<usize, R>::new(), each));
    std::thread::scope(|scope| {
        for _ in 0..jobs.clamp(1, items.len().max(1)) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    let result = job(item);
                    let mut guard = ready.lock().unwrap_or_else(|e| e.into_inner());
                    let (due, waiting, each) = &mut *guard;
                    waiting.insert(i, result);
                    while let Some(result) = waiting.remove(due) {
                        each(*due, result);
                        *due += 1;
                    }
                }
            });
        }
    });
}

/// Threads to use when the caller does not say.
pub fn default_jobs() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_safe_and_stable() {
        assert_eq!(dataset_name("usaid-zm").as_deref(), Some("usaid-zm"));
        assert_eq!(dataset_name("My file (1)").as_deref(), Some("My-file--1"));
        assert_eq!(dataset_name("..").as_deref(), None);
        assert_eq!(dataset_name("é").as_deref(), None);
        assert_eq!(dataset_name(&"a".repeat(201)), None);
    }
    #[test]
    fn one_handle_serves_every_pass_and_notices_a_rewrite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.xml");
        std::fs::write(&path, b"<a/>  \n").unwrap();
        let opened = Opened::open(&path).unwrap();
        let (first, bytes) = opened.fingerprint().unwrap();
        assert_eq!(bytes, 7);
        assert_eq!(fingerprint(&path).unwrap(), (first.clone(), 7));
        // Looking past the end of the document leaves a reader where it was.
        let mut reader = opened.rewound().unwrap();
        let mut start = [0u8; 2];
        reader.read_exact(&mut start).unwrap();
        assert!(opened.blank_after(4).unwrap());
        assert!(!opened.blank_after(1).unwrap());
        let mut rest = String::new();
        reader.read_to_string(&mut rest).unwrap();
        assert_eq!((&start, rest.as_str()), (b"<a", "/>  \n"));
        assert!(opened.unchanged() && !opened.failed());

        // Replaced by rename: the handle keeps the bytes its checksum describes.
        #[cfg(unix)]
        {
            let other = dir.path().join("q.xml");
            std::fs::write(&other, b"<b/><c/>").unwrap();
            std::fs::rename(&other, &path).unwrap();
            assert_eq!(opened.fingerprint().unwrap(), (first, 7));
            assert!(opened.unchanged());
        }

        // Rewritten in place: what the passes read can no longer be trusted.
        let opened = Opened::open(&path).unwrap();
        let mut file = File::options().append(true).open(&path).unwrap();
        file.write_all(b"<d/>").unwrap();
        drop(file);
        assert!(!opened.unchanged());
        assert!(!opened.failed());
    }
    #[test]
    fn work_keeps_input_order() {
        let items: Vec<u64> = (0..100).collect();
        assert_eq!(
            parallel(&items, 8, |n| n * 2),
            items.iter().map(|n| n * 2).collect::<Vec<_>>()
        );
        assert!(parallel(&[] as &[u64], 8, |n| *n).is_empty());
        // Results are handed over one at a time, each after all earlier ones,
        // even when later jobs finish first.
        let mut seen = Vec::new();
        parallel_each(
            &items,
            8,
            |n| {
                std::thread::sleep(std::time::Duration::from_micros(200 - 2 * (*n % 100)));
                n * 2
            },
            |position, doubled| seen.push((position as u64, doubled)),
        );
        let expected: Vec<_> = items.iter().map(|n| (*n, n * 2)).collect();
        assert_eq!(seen, expected);
    }
}
