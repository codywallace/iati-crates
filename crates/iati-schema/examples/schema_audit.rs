// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Local test harness for tools/compare.py. Inputs are length-prefixed XML bytes.
use iati_schema::{Content, Limits, Name, Node, parse, visit};
use serde_json::{Value, json};
use std::io::{Read, Write};
fn key(n: &Name) -> String {
    n.namespace
        .as_ref()
        .map_or_else(|| n.qualified.clone(), |u| format!("{{{u}}}{}", n.local()))
}
fn tree(n: &Node) -> Value {
    let attrs: serde_json::Map<String, Value> = n
        .attributes()
        .iter()
        .filter(|a| a.name.namespace.as_deref() != Some("http://www.w3.org/2000/xmlns/"))
        .map(|a| (key(&a.name), Value::String(a.value.clone())))
        .collect();
    let children: Vec<_> = n
        .content()
        .iter()
        .map(|p| match p {
            Content::Text(s) => Value::String(s.clone()),
            Content::Child(c) => tree(c),
        })
        .collect();
    json!([key(n.name()), attrs, children])
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut reader = std::io::stdin().lock();
    let mut out = std::io::stdout().lock();
    loop {
        let mut size = [0u8; 4];
        reader.read_exact(&mut size)?;
        let n = u32::from_le_bytes(size);
        if n == 0 {
            return Ok(());
        }
        let full = n & (1 << 31) != 0;
        let len = (n & 0x7fff_ffff) as usize;
        if len > 128 << 20 {
            return Err("test envelope too large".into());
        }
        let mut input = vec![0u8; len];
        reader.read_exact(&mut input)?;
        let result = if full {
            parse(input.as_slice(), Limits::default()).map(|r| tree(&r))
        } else {
            visit(input.as_slice(), Limits::default(), |_, _| Ok(())).map(|r| json!(r.records))
        };
        let value = match result {
            Ok(v) => json!({"ok":v}),
            Err(e) => json!({"error":e.message,"path":e.path,"offset":e.offset}),
        };
        serde_json::to_writer(&mut out, &value)?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
}
