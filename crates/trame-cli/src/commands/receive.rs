//! Receive and store an X12 interchange.

use super::{parse_db_path, read_input};
use trame_schema::Registry;
use trame_store::{Direction, InterchangeStatus, Store};
use trame_validate::validate;

/// Run the `receive` command.
///
/// ```text
/// trame receive [file] [--db path]
/// ```
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let db_path = parse_db_path(args);

    // Filter out --db and its value so read_input sees only positional args.
    let filtered: Vec<String> = filter_flags(args);
    let input = read_input(&filtered)?;

    let store = Store::open(db_path)?;
    let record = store.receive(&input, Direction::Inbound)?;

    // Validate the interchange.
    let registry = Registry::new();
    let report = validate(&input, &registry);
    let total_errors = report.total_errors();

    if total_errors == 0 {
        store.update_status(record.id, InterchangeStatus::Validated)?;
        println!("Status:       validated");
    } else {
        store.update_status(record.id, InterchangeStatus::Rejected)?;
        println!("Status:       rejected ({total_errors} error(s))");
    }

    println!("Interchange:  #{}", record.id);
    println!("Control #:    {}", record.isa_control_number);
    println!("Groups:       {}", record.group_count);
    println!("Transactions: {}", record.transaction_count);

    Ok(())
}

/// Remove `--db <path>` from args so other parsers don't trip over them.
fn filter_flags(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip_next = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--db" {
            skip_next = true;
            continue;
        }
        out.push(arg.clone());
    }
    out
}
