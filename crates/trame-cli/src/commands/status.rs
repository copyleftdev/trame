//! Show interchange lifecycle status.

use super::parse_db_path;
use trame_store::Store;

/// Run the `status` command.
///
/// ```text
/// trame status [--db path] [--id N] [--all]
/// ```
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let db_path = parse_db_path(args);
    let store = Store::open(db_path)?;

    if let Some(id) = parse_id(args) {
        let record = store.get_interchange(id)?;
        println!("Interchange #{}", record.id);
        println!("  Control #:    {}", record.isa_control_number);
        println!("  Status:       {}", record.status);
        println!("  Direction:    {}", record.direction);
        println!("  Sender:       {}:{}", record.sender_qualifier, record.sender_id);
        println!("  Receiver:     {}:{}", record.receiver_qualifier, record.receiver_id);
        println!("  Groups:       {}", record.group_count);
        println!("  Transactions: {}", record.transaction_count);
        println!("  Errors:       {}", record.error_count);
        println!("  Created:      {}", record.created_at);
        println!("  Updated:      {}", record.updated_at);
    } else {
        // Show status counts summary.
        let counts = store.status_counts()?;
        let total = store.count()?;

        println!("Interchange Status Summary");
        println!("{:-<36}", "");
        for (status, count) in &counts {
            println!("  {:<16} {:>6}", status.as_str(), count);
        }
        println!("{:-<36}", "");
        println!("  {:<16} {:>6}", "total", total);
    }

    Ok(())
}

/// Parse `--id N` from args.
fn parse_id(args: &[String]) -> Option<i64> {
    for (i, arg) in args.iter().enumerate() {
        if arg == "--id" {
            if let Some(val) = args.get(i + 1) {
                return val.parse().ok();
            }
        }
    }
    None
}
