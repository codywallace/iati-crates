// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Download one named dataset into a new directory and stream the verified XML.
use iati_crates::{
    bulk::{Client, Scope},
    schema,
};
use std::{
    fs::{self, File},
    io::BufReader,
};
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let name = args.next().ok_or("dataset short name")?;
    let dir = args.next().ok_or("new cache directory")?;
    let client = Client::new()?;
    let index = client.index().await?;
    let dataset = index
        .datasets()
        .iter()
        .find(|d| d.short_name == name)
        .ok_or("unknown dataset")?;
    fs::create_dir(&dir)?;
    let result = client.sync(&index, &dir, &[&dataset.id]).await?;
    result.require_complete(Scope::Selected)?;
    let xml = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|s| s == "xml"))
        .ok_or("no verified file")?;
    let mut transactions = 0;
    let header = schema::visit(
        BufReader::new(File::open(xml)?),
        Default::default(),
        |_, node| {
            transactions += node.named("transaction").count();
            Ok(())
        },
    )?;
    println!("{} records, {transactions} transactions", header.records);
    Ok(())
}
