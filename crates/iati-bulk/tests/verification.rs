// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_bulk::{Client, Index, Scope, Snapshot, Status};
use serde_json::json;
use sha1::{Digest, Sha1};
use std::io::{Read, Write};
use zip::write::SimpleFileOptions;
const XML: &[u8] = b"<iati-organisations version='2.03'/>";
const PATH: &str = "iati-data/datasets/test/a.xml";
fn manifest(url: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
 "index_created":"2024-01-01 00:00:00+00:00","index_created_unix_timestamp":1704067200,
 "datasets":[
 {"id":"test-1","reporting_org_id":"org","reporting_org_short_name":"test","short_name":"a",
 "last_known_good_dataset":{"cached_dataset_xml_url":url,"cached_dataset_xml_etag":"\"v1\"","hash":format!("{:x}",Sha1::digest(XML)),"cached_dataset_url_xml":"https://old.example/ignored.xml"},
 "most_recent_get_attempt":{"error_occurred":true}},
 {"id":"test-2","reporting_org_id":"org","reporting_org_short_name":"test","short_name":"b","last_known_good_dataset":{"cached_dataset_xml_url":null}}
 ]
 })).unwrap()
}
fn archive(path: &str, body: &[u8], extra: bool) -> tempfile::NamedTempFile {
    let mut f = tempfile::NamedTempFile::new().unwrap();
    let mut w = zip::ZipWriter::new(&mut f);
    let opt = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    w.start_file("iati-data/datasets-full.json", opt).unwrap();
    w.write_all(&manifest("https://bulk-data.iatistandard.org/test/a.xml"))
        .unwrap();
    w.start_file(path, opt).unwrap();
    w.write_all(body).unwrap();
    if extra {
        w.start_file("iati-data/datasets/test/b.xml", opt).unwrap();
        w.write_all(body).unwrap()
    }
    w.finish().unwrap();
    f
}
#[test]
fn cached_is_distinct_from_registered() {
    let f = archive(PATH, XML, false);
    let mut a = Snapshot::open(f.path()).unwrap();
    let v = a.verify().unwrap();
    assert!(v.require_complete(Scope::Cached).is_ok());
    assert!(v.require_complete(Scope::Registered).is_err());
    assert_eq!(v.unavailable(), 1);
    assert!(v.outcomes[0].alias_conflict);
    assert!(v.outcomes[0].stale);
    assert_eq!(v.outcomes[0].root.as_deref(), Some("iati-organisations"));
    assert_eq!(v.digest().unwrap(), a.verify().unwrap().digest().unwrap());
    a.limits.expanded = 4;
    assert!(a.verify().is_err());
    let missing = archive(PATH, b"x", false);
    assert_eq!(
        Snapshot::open(missing.path())
            .unwrap()
            .verify()
            .unwrap()
            .outcomes[0]
            .status,
        Status::Mismatch
    );
    let bad = archive("iati-data/../escape", XML, false);
    assert!(Snapshot::open(bad.path()).unwrap().verify().is_err());
    let doubled = archive(PATH, XML, true);
    let mut bytes = std::fs::read(doubled.path()).unwrap();
    for pos in 0..bytes.len() - 5 {
        if &bytes[pos..pos + 5] == b"b.xml" {
            bytes[pos] = b'a'
        }
    }
    std::fs::write(doubled.path(), bytes).unwrap();
    assert!(Snapshot::open(doubled.path()).unwrap().verify().is_err());
    let mut b = std::fs::read(f.path()).unwrap();
    let i = b.windows(XML.len()).position(|s| s == XML).unwrap();
    b[i + 1] = b'x';
    std::fs::write(f.path(), b).unwrap();
    assert!(
        Snapshot::open(f.path())
            .unwrap()
            .verify()
            .unwrap()
            .require_complete(Scope::Cached)
            .is_err()
    );
}
fn server(
    replies: Vec<(usize, &'static str, &'static [u8], usize)>,
) -> (String, std::thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let handle = std::thread::spawn(move || {
        for (status, etag, body, length) in replies {
            let (mut conn, _) = listener.accept().unwrap();
            conn.set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut req = [0; 4096];
            let n = conn.read(&mut req).unwrap();
            assert!(
                String::from_utf8_lossy(&req[..n])
                    .to_lowercase()
                    .contains("if-match: \"v1\"")
            );
            write!(conn,"HTTP/1.1 {status} test\r\nconnection: close\r\ncontent-length: {length}\r\netag: \"{etag}\"\r\nretry-after: 0\r\n\r\n").unwrap();
            conn.write_all(body).unwrap();
        }
    });
    (base, handle)
}
#[tokio::test]
async fn interrupted_then_recovered_and_reused() {
    let (url, h) = server(vec![
        (429, "v1", b"", 0),
        (503, "v1", b"", 0),
        (200, "v1", b"bad", 10),
        (200, "v1", XML, XML.len()),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let ix = Index::parse(&manifest(&url)).unwrap();
    let c = Client::at(&url).unwrap();
    let a = c.sync(&ix, dir.path(), &[]).await.unwrap();
    assert_eq!(a.outcomes[0].status, Status::Downloaded);
    h.join().unwrap();
    // No server remains. A second download attempt would fail.
    let b = c.sync(&ix, dir.path(), &[]).await.unwrap();
    assert_eq!(b.outcomes[0].status, Status::Reused);
}
#[tokio::test]
async fn never_promote_stale_or_mismatched_bytes() {
    for (tag, body) in [("v2", XML), ("v1", &b"bad"[..])] {
        let (url, h) = server(vec![(200, tag, body, body.len())]);
        let dir = tempfile::tempdir().unwrap();
        let ix = Index::parse(&manifest(&url)).unwrap();
        let a = Client::at(&url)
            .unwrap()
            .sync(&ix, dir.path(), &[])
            .await
            .unwrap();
        assert!(a.require_complete(Scope::Cached).is_err());
        assert!(
            dir.path()
                .read_dir()
                .unwrap()
                .all(|e| e.unwrap().path().extension().unwrap() == "json")
        );
        h.join().unwrap();
    }
}

#[test]
fn cross_check_every_embedded_index() {
    let base = manifest("https://bulk-data.iatistandard.org/test/a.xml");
    let mut minimal: serde_json::Value = serde_json::from_slice(&base).unwrap();
    minimal["datasets"][0]["short_name"] = json!("different");
    for (name, bytes) in [
        ("datasets-minimal",serde_json::to_vec(&minimal).unwrap()),
        ("reporting-orgs",serde_json::to_vec(&json!({"index_created_unix_timestamp":1704067200,"reporting_orgs":[{"id":"org","short_name":"other"}]})).unwrap())
    ] {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        let mut w = zip::ZipWriter::new(&mut f);
        let opt=SimpleFileOptions::default();
        for (filename,body) in [("iati-data/datasets-full.json",&base[..]), (PATH,XML), (&format!("iati-data/{name}.json"),&bytes[..])] {
            w.start_file(filename,opt).unwrap();
            w.write_all(body).unwrap();
        }
        w.finish().unwrap();
        assert!(Snapshot::open(f.path()).unwrap().verify().is_err());
    }
    for key in [".", "..", "x/y", "x\\y", ""] {
        minimal["datasets"][0]["short_name"] = json!(key);
        assert!(Index::parse(&serde_json::to_vec(&minimal).unwrap()).is_err());
    }
}

#[tokio::test]
async fn selected_files_respect_concurrency_and_small_write_buffers() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    };
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let mut raw: serde_json::Value = serde_json::from_slice(&manifest(&base)).unwrap();
    let mut items = vec![];
    for n in 0..7 {
        let mut dataset = raw["datasets"][0].clone();
        dataset["id"] = json!(format!("id-{n}"));
        dataset["short_name"] = json!(format!("file-{n}"));
        items.push(dataset);
    }
    raw["datasets"] = json!(items);
    let index = Index::parse(&serde_json::to_vec(&raw).unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut client = Client::at(&base).unwrap();
    client.concurrency = 2;
    client.write_buffer = 3;
    client.retries = 0;
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let max = peak.clone();
    let handle = std::thread::spawn(move || {
        let mut workers = Vec::new();
        for _ in 0..6 {
            let (mut stream, _) = listener.accept().unwrap();
            let (pending, high) = (active.clone(), max.clone());
            workers.push(std::thread::spawn(move ||{
                let mut request=[0;4096];
                assert!(stream.read(&mut request).unwrap()>0);
                high.fetch_max(pending.fetch_add(1,SeqCst)+1,SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(25));
                pending.fetch_sub(1,SeqCst);
                write!(stream,"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\nETag: \"v1\"\r\n\r\n",XML.len()).unwrap();
                stream.write_all(XML).unwrap();
            }));
        }
        for child in workers {
            child.join().unwrap();
        }
    });
    let ids = ["id-0", "id-1", "id-2", "id-3", "id-4", "id-5"];
    let audit = client.sync(&index, dir.path(), &ids).await.unwrap();
    audit.require_complete(Scope::Selected).unwrap();
    assert!(audit.require_complete(Scope::Registered).is_err());
    assert_eq!(audit.outcomes[6].status, Status::Excluded);
    handle.join().unwrap();
    assert_eq!(peak.load(SeqCst), 2);
    assert!(client.sync(&index, dir.path(), &["absent"]).await.is_err());
    let file = dir
        .path()
        .read_dir()
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().unwrap() == "xml")
        .unwrap();
    std::fs::write(&file, b"corrupt").unwrap();
    let retry = client.sync(&index, dir.path(), &ids).await.unwrap();
    assert!(retry.require_complete(Scope::Selected).is_err());
    assert_eq!(
        retry
            .outcomes
            .iter()
            .filter(|o| o.status == Status::Reused)
            .count(),
        5
    );
}

#[tokio::test]
async fn oversize_and_changed_manifests_never_reuse_the_wrong_file() {
    let (url, h) = server(vec![
        (200, "v1", XML, XML.len()),
        (200, "v1", XML, XML.len()),
        (200, "v1", b"new", 3),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let mut client = Client::at(&url).unwrap();
    let index = Index::parse(&manifest(&url)).unwrap();
    client.limits.file = 3;
    let capped = client.sync(&index, dir.path(), &["test-1"]).await.unwrap();
    assert!(matches!(capped.outcomes[0].status, Status::Failed(_)));
    client.limits.file = 1024;
    client
        .sync(&index, dir.path(), &["test-1"])
        .await
        .unwrap()
        .require_complete(Scope::Selected)
        .unwrap();
    let mut raw: serde_json::Value = serde_json::from_slice(&manifest(&url)).unwrap();
    raw["datasets"][0]["last_known_good_dataset"]["hash"] =
        json!(format!("{:x}", Sha1::digest(b"new")));
    let changed = Index::parse(&serde_json::to_vec(&raw).unwrap()).unwrap();
    let audit = client
        .sync(&changed, dir.path(), &["test-1"])
        .await
        .unwrap();
    assert_eq!(audit.outcomes[0].status, Status::Downloaded);
    assert_eq!(audit.outcomes[0].bytes, 3);
    h.join().unwrap();
}

#[test]
fn inventory_recognises_utf16_without_changing_the_hashed_bytes() {
    for be in [true, false] {
        let units =
            std::iter::once(0xfeffu16).chain(std::str::from_utf8(XML).unwrap().encode_utf16());
        let bytes = units
            .flat_map(|u| if be { u.to_be_bytes() } else { u.to_le_bytes() })
            .collect::<Vec<_>>();
        let f = archive(PATH, &bytes, false);
        let result = Snapshot::open(f.path()).unwrap().verify().unwrap();
        let item = &result.outcomes[0];
        assert_eq!(item.version.as_deref(), Some("2.03"));
        assert_eq!(item.root.as_deref(), Some("iati-organisations"));
        assert_eq!(item.bytes, bytes.len() as u64);
        assert_eq!(item.status, Status::Mismatch); // manifest intentionally hashes UTF-8
    }
}
