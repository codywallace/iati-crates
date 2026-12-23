// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Small synthetic publications carried inside the command, so the first query
//! needs no download. None of them is publisher data.
use crate::{Error, Result};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// File name and content. Each file is a copy of one of the workspace's offline
/// test fixtures, kept inside this package so that a published crate builds. A
/// test fails when a copy and its fixture differ.
pub const FILES: [(&str, &[u8]); 5] = [
    ("education.xml", include_bytes!("../samples/education.xml")),
    (
        "shared-countries.xml",
        include_bytes!("../samples/shared-countries.xml"),
    ),
    (
        "value-dates.xml",
        include_bytes!("../samples/value-dates.xml"),
    ),
    (
        "organisation.xml",
        include_bytes!("../samples/organisation.xml"),
    ),
    ("rates.json", include_bytes!("../samples/rates.json")),
];

/// The workspace fixture each sample is a copy of.
#[cfg(test)]
const FIXTURES: [(&str, &str); 5] = [
    ("education.xml", "full-activity.xml"),
    ("shared-countries.xml", "country.xml"),
    ("value-dates.xml", "wwf.xml"),
    ("organisation.xml", "full-organisation.xml"),
    ("rates.json", "rates.json"),
];

const README: &str = "\
Synthetic IATI publications for trying the iati command offline.
Every organisation, activity, amount and exchange rate here is invented.
Never use rates.json for a real valuation.

  iati totals . --type 3
  iati totals . --type 3 --by recipient
  iati totals . --type 3 --to USD --rates rates.json
  iati export . --out ../iati-data
";

/// Write the sample files into a directory, creating it if needed.
/// An existing file is left alone unless `force` is set.
pub fn write(dir: &Path, force: bool) -> Result<Vec<PathBuf>> {
    fs::create_dir_all(dir).map_err(Error::io(dir.display()))?;
    let files = FILES
        .iter()
        .copied()
        .chain([("README.txt", README.as_bytes())]);
    if !force {
        let existing: Vec<_> = files
            .clone()
            .filter(|(name, _)| dir.join(name).exists())
            .map(|(name, _)| name)
            .collect();
        if !existing.is_empty() {
            return Err(Error::Destination(format!(
                "{} already holds {}. Choose another directory or pass --force",
                dir.display(),
                existing.join(", ")
            )));
        }
    }
    let mut written = vec![];
    for (name, content) in files {
        let path = dir.join(name);
        let mut file = fs::File::create(&path).map_err(Error::io(path.display()))?;
        file.write_all(content).map_err(Error::io(path.display()))?;
        written.push(path);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sample_is_its_workspace_fixture() {
        // A published package holds only its own files. There is nothing to compare then.
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../iati-crates/tests/data");
        if !fixtures.is_dir() {
            return;
        }
        for ((name, content), (sample, fixture)) in FILES.iter().zip(FIXTURES) {
            assert_eq!(*name, sample);
            let expected = fs::read(fixtures.join(fixture)).unwrap();
            assert!(
                *content == expected.as_slice(),
                "samples/{name} differs from tests/data/{fixture}. Copy the fixture again"
            );
        }
    }
}
