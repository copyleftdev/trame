//! View audit trail for an interchange.

use super::parse_db_path;
use trame_store::Store;

/// Run the `audit` command.
///
/// ```text
/// trame audit <id> [--db path]
/// ```
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let db_path = parse_db_path(args);

    let id = args
        .iter()
        .find(|a| !a.starts_with('-') && *a != "--db")
        .and_then(|a| a.parse::<i64>().ok())
        .ok_or("usage: trame audit <id> [--db path]")?;

    let store = Store::open(db_path)?;
    let entries = store.get_audit_trail(id)?;

    if entries.is_empty() {
        println!("No audit entries for interchange #{id}.");
    } else {
        println!("Audit trail for interchange #{id}:");
        println!("{:<24} {:<16} DETAIL", "TIMESTAMP", "ACTION");
        println!("{:-<64}", "");
        for entry in &entries {
            let detail = entry.detail.as_deref().unwrap_or("");
            println!("{:<24} {:<16} {detail}", entry.created_at, entry.action);
        }
    }

    Ok(())
}
