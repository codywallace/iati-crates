// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Record which sources this executable is built from.
//!
//! A dataset names the program that wrote it. A release is named by its source
//! revision, which is the same on every platform. Any other build is named by a
//! digest of the source files it can see, so a changed reader never passes for
//! the one before it.
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    let package = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("set by Cargo"));
    println!("cargo:rerun-if-env-changed=IATI_BUILD_COMMIT");
    let build = packaged(&package)
        .or_else(|| declared(&package))
        .unwrap_or_else(|| format!("source:{}", digest(&package)));
    println!("cargo:rustc-env=IATI_BUILD={build}");
}

/// A full lowercase commit identifier, and nothing else.
fn commit(text: &str) -> Option<&str> {
    (text.len() == 40 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .then_some(text)
}

/// The revision Cargo recorded when it packaged a clean tree for the registry.
fn packaged(package: &Path) -> Option<String> {
    let path = package.join(".cargo_vcs_info.json");
    let text = fs::read_to_string(&path).ok()?;
    println!("cargo:rerun-if-changed={}", path.display());
    // A package made from a tree with uncommitted changes is not that revision.
    let dirty = text.split("\"dirty\"").nth(1).is_some_and(|rest| {
        rest.trim_start_matches([' ', ':', '\n', '\r', '\t'])
            .starts_with("true")
    });
    if dirty {
        return None;
    }
    let value = text.split("\"sha1\"").nth(1)?.split('"').nth(1)?;
    commit(value).map(|commit| format!("commit:{commit}"))
}

/// The revision a release build declares. A checkout must be at that revision
/// with no changed files, or the name would be a false one.
fn declared(package: &Path) -> Option<String> {
    let value = env::var("IATI_BUILD_COMMIT")
        .ok()
        .filter(|v| !v.is_empty())?;
    let Some(commit) = commit(&value) else {
        panic!("IATI_BUILD_COMMIT must be a full lowercase commit identifier, not {value:?}");
    };
    let root = package.join("../..");
    if root.join(".git").exists() {
        let git = |arguments: &[&str]| {
            let output = Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(arguments)
                .output()
                .ok()?;
            output
                .status
                .success()
                .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        };
        if let Some(head) = git(&["rev-parse", "HEAD"]) {
            assert!(
                head == commit,
                "IATI_BUILD_COMMIT is {commit} but the checkout is at {head}"
            );
        }
        if let Some(changed) = git(&["status", "--porcelain", "--untracked-files=no"]) {
            assert!(
                changed.is_empty(),
                "IATI_BUILD_COMMIT is set but the checkout has changed files:\n{changed}"
            );
        }
    }
    Some(format!("commit:{commit}"))
}

/// A path below `base`, with forward slashes on every platform.
fn name(base: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(base).ok()?;
    Some(
        relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

/// Every file below a directory.
fn walk(base: &Path, dir: &Path, found: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(base, &path, found);
        } else if let Some(name) = name(base, &path) {
            found.push((name, path));
        }
    }
}

/// The files of one package that decide what its code does.
fn sources(base: &Path, package: &Path, found: &mut Vec<(String, PathBuf)>) {
    for file in ["Cargo.toml", "build.rs"] {
        let path = package.join(file);
        if let (true, Some(name)) = (path.is_file(), name(base, &path)) {
            println!("cargo:rerun-if-changed={}", path.display());
            found.push((name, path));
        }
    }
    for directory in ["src", "samples"] {
        let path = package.join(directory);
        if path.is_dir() {
            println!("cargo:rerun-if-changed={}", path.display());
            walk(base, &path, found);
        }
    }
}

/// A digest of the sources, the same on every platform for the same files.
fn digest(package: &Path) -> String {
    let root = package.join("../..");
    let mut found = vec![];
    if root.join("crates").is_dir() && root.join("Cargo.toml").is_file() {
        // In the workspace every member is counted. The command links most of
        // them, and counting one too many only costs a rebuild.
        for file in ["Cargo.toml", "Cargo.lock"] {
            let path = root.join(file);
            if path.is_file() {
                println!("cargo:rerun-if-changed={}", path.display());
                found.push((file.to_owned(), path));
            }
        }
        let members: Vec<PathBuf> = fs::read_dir(root.join("crates"))
            .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
            .unwrap_or_default();
        for member in members.iter().filter(|member| member.is_dir()) {
            sources(&root, member, &mut found);
        }
    } else {
        // A package on its own. Its dependencies are named by their versions.
        let lock = package.join("Cargo.lock");
        if lock.is_file() {
            println!("cargo:rerun-if-changed={}", lock.display());
            found.push(("Cargo.lock".to_owned(), lock));
        }
        sources(package, package, &mut found);
    }
    found.sort();
    let mut hash = Sha256::new();
    for (name, path) in &found {
        let bytes =
            fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        // A checkout may use either line ending. The digest must not depend on it.
        let text: Vec<u8> = bytes
            .iter()
            .enumerate()
            .filter(|(i, byte)| **byte != b'\r' || bytes.get(i + 1) != Some(&b'\n'))
            .map(|(_, byte)| *byte)
            .collect();
        hash.update(name.as_bytes());
        hash.update([0]);
        hash.update((text.len() as u64).to_be_bytes());
        hash.update(&text);
    }
    hash.finalize()[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
