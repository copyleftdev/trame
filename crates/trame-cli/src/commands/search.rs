//! Query stored interchanges.

use super::parse_db_path;
use trame_store::{InterchangeStatus, Store};

/// Run the `search` command.
///
/// ```text
/// trame search [--db path] [--status S] [--sender S] [--receiver R] [--type T] [--limit N]
/// ```
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let db_path = parse_db_path(args);
    let store = Store::open(db_path)?;

    let mut query = store.query();

    if let Some(status_str) = parse_flag(args, "--status") {
        let status = InterchangeStatus::parse_str(&status_str)
            .ok_or_else(|| format!("unknown status: {status_str}"))?;
        query = query.status(status);
    }
    if let Some(sender) = parse_flag(args, "--sender") {
        query = query.sender(&sender);
    }
    if let Some(receiver) = parse_flag(args, "--receiver") {
        query = query.receiver(&receiver);
    }
    if let Some(tx_type) = parse_flag(args, "--type") {
        query = query.transaction_type(&tx_type);
    }
    if let Some(limit_str) = parse_flag(args, "--limit") {
        let limit: u32 = limit_str.parse().map_err(|_| "invalid --limit value")?;
        query = query.limit(limit);
    }

    let results = query.execute()?;

    if results.is_empty() {
        println!("No interchanges found.");
    } else {
        println!(
            "{:<6} {:<12} {:<12} {:<16} {:<16} {:<12} {:<4} {:<4}",
            "ID", "CONTROL#", "STATUS", "SENDER", "RECEIVER", "DATE", "GRP", "TXN"
        );
        println!("{:-<86}", "");
        for r in &results {
            println!(
                "{:<6} {:<12} {:<12} {:<16} {:<16} {:<12} {:<4} {:<4}",
                r.id,
                r.isa_control_number,
                r.status,
                r.sender_id,
                r.receiver_id,
                r.interchange_date,
                r.group_count,
                r.transaction_count,
            );
        }
        println!();
        println!("{} interchange(s) found.", results.len());
    }

    Ok(())
}

/// Parse a `--flag VALUE` pair from args.
fn parse_flag(args: &[String], flag: &str) -> Option<String> {
    for (i, arg) in args.iter().enumerate() {
        if arg == flag {
            return args.get(i + 1).cloned();
        }
    }
    None
}
