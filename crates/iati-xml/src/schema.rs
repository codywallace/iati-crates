// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Feed the existing projection builder directly from checked schema nodes.
use super::*;
use iati_schema::{Node as Source, Version};

fn project(
    node: &Source,
    stack: &mut Vec<Node>,
    builder: &mut Builder,
    options: &Options,
) -> Result<Option<Record>> {
    let Some(rule) = node.rule() else {
        return Ok(None);
    };
    if stack.len() >= options.max_depth {
        return Err(ParseError::Limit("depth"));
    }
    let mut item = Node::new(rule.name, stack, false);
    if stack.is_empty() {
        item.lang = node.inherited_language().map(String::from);
    }
    for a in node.attributes() {
        if a.value.len() > options.max_text {
            return Err(ParseError::Limit("attribute length"));
        }
        if a.name.qualified == "xml:lang" {
            item.lang = Some(a.value.clone());
        }
        item.add_attribute(&a.name.qualified, &a.value);
    }
    builder.start(&item, stack, options)?;
    if item.scalar() {
        let value = node.text().ok_or(ParseError::Invalid("mixed scalar"))?;
        if value.len() > options.max_text {
            return Err(ParseError::Limit("text length"));
        }
        item.text.push_str(value);
    }
    stack.push(item);
    for child in node.children() {
        if project(child, stack, builder, options)?.is_some() {
            return Err(ParseError::Invalid("nested record"));
        }
    }
    builder.finish(&stack.pop().expect("paired source node"), options)
}

/// Narrow a single validated activity into the financial model. The default
/// projection checks type and currency eligibility without making any FX requests.
pub fn from_schema(activity: &Source) -> Result<Activity> {
    from_schema_with(
        activity,
        &Options {
            strict: true,
            legacy: true,
            ..Default::default()
        },
    )
}

/// Choose the same projection policy as the lightweight XML reader. Input byte
/// and token limits apply when reading the original schema document.
pub fn from_schema_with(activity: &Source, options: &Options) -> Result<Activity> {
    let rule = activity
        .rule()
        .filter(|r| r.name == "iati-activity")
        .ok_or(ParseError::Invalid("expected activity"))?;
    if !options.legacy && rule.version != Version::V203 {
        return Err(ParseError::Unsupported("legacy schema".into()));
    }
    let mut builder = Builder::default();
    let mut stack = Vec::new();
    match project(activity, &mut stack, &mut builder, options) {
        Ok(Some(Record::Activity(a))) => Ok(*a),
        Ok(_) => Err(ParseError::Invalid("expected activity")),
        Err(cause) => Err(ParseError::At {
            source_name: options.source.clone(),
            offset: activity.offset().unwrap_or(0),
            path: stack.iter().map(|n| format!("/{}", n.name)).collect(),
            id: builder.identifier(),
            ordinal: 1,
            transaction: builder.tx_number(),
            cause: Box::new(cause),
        }),
    }
}
