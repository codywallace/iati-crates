// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Explicitly choose a full verified archive or one or more dataset IDs.
use iati_bulk::{Client, Scope};
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let client = match std::env::var("IATI_MIRROR_URL") {
        Ok(url) => Client::at(&url)?,
        Err(std::env::VarError::NotPresent) => Client::new()?,
        Err(e) => return Err(e.into()),
    };
    match args.as_slice() {
        [mode, dir] if mode == "archive" => {
            let snapshot = client.download_archive(dir).await?;
            println!("{}", snapshot.path().display());
        }
        [mode, dir, rest @ ..] if mode == "datasets" && !rest.is_empty() => {
            let index = client.index().await?;
            let ids: Vec<_> = rest.iter().map(String::as_str).collect();
            let audit = client.sync(&index, dir, &ids).await?;
            for item in &audit.outcomes {
                if item.status != iati_bulk::Status::Excluded {
                    println!("{} {:?}", item.id, item.status);
                }
            }
            audit.require_complete(Scope::Selected)?;
        }
        _ => return Err("usage: fetch archive DIR | fetch datasets DIR ID [ID ...]".into()),
    }
    Ok(())
}
