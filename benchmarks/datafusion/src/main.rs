// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! An experiment: query a dataset written by `iati export` with an embedded engine.
//!
//! ```text
//! iati-query-prototype DATASET sql "SELECT ..." [--explain] [--memory MEGABYTES] [--partitions N]
//! iati-query-prototype DATASET totals [--type 3] [--by recipient|sector] [--sector CODE]...
//!                      [--converted] [--plan] [--sql duckdb|postgres]
//! ```
//!
//! `sql` runs any statement over the tables. `totals` takes a typed request and
//! compiles it to a logical plan, so the rules an analyst can get wrong are fixed
//! in one place: a sector filter is a semi-join that keeps each payment once, a
//! breakdown reads the table where each payment is already divided and groups a
//! code within its own code list, periods come from the transaction date and
//! currencies are never added together.
//! `--sql` prints that plan as SQL for another engine instead of running it.
use datafusion::{
    arrow::{csv::Writer, util::pretty::pretty_format_batches},
    common::JoinType,
    datasource::{
        file_format::parquet::ParquetFormat,
        listing::{ListingOptions, ListingTable, ListingTableConfig, ListingTableUrl},
    },
    error::{DataFusionError, Result},
    execution::runtime_env::RuntimeEnvBuilder,
    functions::datetime::expr_fn::date_part,
    functions_aggregate::expr_fn::{count, sum},
    logical_expr::{LogicalPlan, SortExpr},
    prelude::*,
};
use datafusion_sql::unparser::{
    Unparser,
    dialect::{Dialect, DuckDBDialect, PostgreSqlDialect},
};
use std::{path::Path, sync::Arc, time::Instant};

const TABLES: [&str; 5] = [
    "transactions",
    "allocations",
    "recipients",
    "sectors",
    "valuations",
];

/// What an analyst asks for, in the terms of the data and not of an engine.
#[derive(Default)]
struct Request {
    /// Transaction type code. `None` keeps every type.
    kind: Option<String>,
    /// Divide each payment among its recipients or sectors.
    by: Option<&'static str>,
    /// Keep payments of activities working in any of these sectors.
    sectors: Vec<String>,
    /// Total the converted amount and count what could not be priced.
    converted: bool,
}

fn usage(message: &str) -> DataFusionError {
    DataFusionError::Plan(message.to_owned())
}

/// Register each table with the files the manifest lists for it.
///
/// The manifest is the only pointer to an export. The table directories can also
/// hold files of earlier exports, kept for readers that began before the last one.
async fn open(
    dataset: &Path,
    megabytes: Option<usize>,
    partitions: Option<usize>,
) -> Result<SessionContext> {
    let manifest = std::fs::read_to_string(dataset.join("manifest.json"))?;
    let manifest: serde_json::Value =
        serde_json::from_str(&manifest).map_err(|e| usage(&format!("manifest.json: {e}")))?;
    if manifest["format"] != "iati-dataset/v2" {
        return Err(usage("not an iati-dataset/v2 manifest"));
    }
    let mut config = SessionConfig::new().with_information_schema(true);
    if let Some(partitions) = partitions {
        // Fewer partitions hold fewer sort buffers at once, which a small memory limit needs.
        config = config.with_target_partitions(partitions);
    }
    let ctx = match megabytes {
        // With a limit, operators that can spill write to temporary files instead of failing.
        Some(megabytes) => {
            let runtime = RuntimeEnvBuilder::new()
                .with_memory_limit(megabytes * 1024 * 1024, 1.0)
                .build_arc()?;
            SessionContext::new_with_config_rt(config, runtime)
        }
        None => SessionContext::new_with_config(config),
    };
    for table in TABLES {
        let listed: Vec<String> = manifest["tables"][table]["files"]
            .as_array()
            .map(|files| {
                files
                    .iter()
                    .filter_map(|path| path.as_str())
                    .map(|path| dataset.join(path).display().to_string())
                    .collect()
            })
            .unwrap_or_default();
        if listed.is_empty() {
            continue;
        }
        let urls = listed
            .iter()
            .map(ListingTableUrl::parse)
            .collect::<Result<Vec<_>>>()?;
        let options = ListingOptions::new(Arc::new(ParquetFormat::default()))
            .with_file_extension(".parquet");
        let config = ListingTableConfig::new_with_multi_paths(urls)
            .with_listing_options(options)
            .infer_schema(&ctx.state())
            .await?;
        ctx.register_table(table, Arc::new(ListingTable::try_new(config)?))?;
    }
    Ok(ctx)
}

/// Compile a typed request to a logical plan.
async fn compile(ctx: &SessionContext, request: &Request) -> Result<LogicalPlan> {
    // A breakdown reads the shares table, where the parts of each payment add up to it.
    let source = match request.by {
        Some("recipient") => "recipients",
        Some("sector") => "sectors",
        _ => "transactions",
    };
    let mut rows = ctx.table(source).await?;
    if !request.sectors.is_empty() {
        // Membership, not a join: an activity with two matching sectors keeps each payment once.
        let codes = request.sectors.iter().map(|c| lit(c.as_str())).collect();
        let matching = ctx
            .table("allocations")
            .await?
            .filter(
                col("dimension")
                    .eq(lit("sector"))
                    .and(col("code").in_list(codes, false)),
            )?
            .select(vec![
                col("snapshot").alias("m_snapshot"),
                col("dataset").alias("m_dataset"),
                col("activity_ordinal").alias("m_activity"),
            ])?;
        rows = rows.join(
            matching,
            JoinType::LeftSemi,
            &["snapshot", "dataset", "activity_ordinal"],
            &["m_snapshot", "m_dataset", "m_activity"],
            None,
        )?;
    }
    // The type filter sits above the membership test. The engine's optimiser pushes it
    // down for execution. Below the semi-join, version 56.0.0 leaves it out of the SQL
    // it prints for other engines.
    if let Some(kind) = &request.kind {
        rows = rows.filter(col("type_code").eq(lit(kind.as_str())))?;
    }
    // Periods come from the transaction date. The value date only selects a rate.
    let mut group = vec![
        col("type_code"),
        date_part(lit("year"), col("transaction_date")).alias("year"),
    ];
    let mut names = vec!["type_code", "year"];
    if request.by.is_some() {
        // A code is totalled within its own list. An absent vocabulary is the default
        // list and countries have none, as `iati totals --by` reads them.
        let listed = col("code")
            .is_not_null()
            .and(col("dimension").not_eq(lit("recipient-country")));
        let list = coalesce(vec![nullif(col("vocabulary"), lit("")), lit("1")]);
        group.push(col("code"));
        group.push(when(listed, list).end()?.alias("vocabulary"));
        names.extend(["code", "vocabulary"]);
    }
    if !request.converted {
        // Amounts in different currencies are never added together.
        group.push(col("currency"));
        names.push("currency");
    }
    let measures = |value: Expr| {
        let mut measures = vec![];
        if request.converted {
            // One target currency. A payment without a rate stays out of the sum and is counted.
            measures.push(count(value.clone()).alias("priced"));
        }
        measures.push(count(lit(1)).alias("transactions"));
        measures.push(sum(value).alias("amount"));
        measures
    };
    let value = col(if request.converted {
        "converted_amount"
    } else {
        "amount"
    });
    let totals = if request.by.is_some() {
        // A transaction can have two parts in one group, for example when its activity
        // lists one code twice. Its parts are added first, so it is counted once.
        let mut parts = group;
        parts.extend(
            [
                "snapshot",
                "dataset",
                "activity_ordinal",
                "transaction_ordinal",
            ]
            .map(col),
        );
        // Named, so that the plan printer writes this step as a subquery. Without a
        // name version 56.0.0 leaves the whole step out of the SQL it prints.
        rows.aggregate(parts, vec![sum(value).alias("part")])?
            .alias("parts")?
            .aggregate(
                names.iter().map(|name| col(*name)).collect(),
                measures(col("part")),
            )?
    } else {
        rows.aggregate(group, measures(value))?
    };
    let order: Vec<SortExpr> = names
        .iter()
        .map(|name| col(*name).sort(true, !matches!(*name, "type_code" | "year")))
        .collect();
    let plan = totals.sort(order)?;
    Ok(plan.logical_plan().clone())
}

async fn show(ctx: &SessionContext, frame: DataFrame, explain: bool) -> Result<()> {
    let began = Instant::now();
    if explain {
        let plan = frame.explain(false, true)?.collect().await?;
        println!("{}", pretty_format_batches(&plan)?);
    } else {
        let batches = frame.collect().await?;
        let mut out = Writer::new(std::io::stdout());
        for batch in &batches {
            out.write(batch)?;
        }
    }
    let pool = ctx.runtime_env().memory_pool.reserved();
    eprintln!(
        "{:.3} s, {} bytes still reserved",
        began.elapsed().as_secs_f64(),
        pool
    );
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let dataset = args
        .next()
        .ok_or_else(|| usage("give a dataset directory"))?;
    let command = args.next().ok_or_else(|| usage("give sql or totals"))?;
    let mut rest: Vec<String> = args.collect();
    let mut take = |flag: &str| -> Option<String> {
        let at = rest.iter().position(|a| a == flag)?;
        rest.remove(at);
        (at < rest.len()).then(|| rest.remove(at))
    };
    let megabytes = take("--memory").and_then(|m| m.parse().ok());
    let partitions = take("--partitions").and_then(|n| n.parse().ok());
    let ctx = open(Path::new(&dataset), megabytes, partitions).await?;
    match command.as_str() {
        "sql" => {
            let explain = rest.iter().any(|a| a == "--explain");
            let text = rest
                .iter()
                .find(|a| !a.starts_with("--"))
                .ok_or_else(|| usage("give a statement"))?;
            show(&ctx, ctx.sql(text).await?, explain).await
        }
        "totals" => {
            let mut request = Request {
                kind: take("--type"),
                ..Request::default()
            };
            request.by = match take("--by").as_deref() {
                Some("recipient") => Some("recipient"),
                Some("sector") => Some("sector"),
                Some(other) => return Err(usage(&format!("--by {other} is not known"))),
                None => None,
            };
            while let Some(code) = take("--sector") {
                request.sectors.push(code);
            }
            let dialect = take("--sql");
            request.converted = rest.iter().any(|a| a == "--converted");
            let plan = compile(&ctx, &request).await?;
            if rest.iter().any(|a| a == "--plan") {
                println!("{}", plan.display_indent());
                return Ok(());
            }
            if let Some(name) = dialect {
                let dialect: Arc<dyn Dialect> = match name.as_str() {
                    "duckdb" => Arc::new(DuckDBDialect::new()),
                    "postgres" => Arc::new(PostgreSqlDialect {}),
                    other => return Err(usage(&format!("--sql {other} is not known"))),
                };
                println!("{}", Unparser::new(dialect.as_ref()).plan_to_sql(&plan)?);
                return Ok(());
            }
            show(&ctx, DataFrame::new(ctx.state(), plan), false).await
        }
        other => Err(usage(&format!("{other} is not a command"))),
    }
}
