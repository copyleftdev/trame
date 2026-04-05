//! Manage trading partners.

use super::parse_db_path;
use trame_store::{Direction, Store};

/// Run the `partners` command.
///
/// ```text
/// trame partners [--db path] [--add NAME QUALIFIER ID] [--list]
/// ```
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let db_path = parse_db_path(args);
    let store = Store::open(db_path)?;

    if let Some((name, qualifier, identifier)) = parse_add(args) {
        let partner = store.register_partner(&name, &qualifier, &identifier, Direction::Inbound)?;
        println!("Registered partner #{}", partner.id);
        println!("  Name:       {}", partner.name);
        println!("  Qualifier:  {}", partner.qualifier);
        println!("  Identifier: {}", partner.identifier);
        println!("  Direction:  {}", partner.direction);
    } else {
        // Default: list all partners.
        let partners = store.list_partners()?;
        if partners.is_empty() {
            println!("No trading partners registered.");
        } else {
            println!(
                "{:<6} {:<20} {:<6} {:<16} {:<10} {:<6}",
                "ID", "NAME", "QUAL", "IDENTIFIER", "DIRECTION", "ACTIVE"
            );
            println!("{:-<70}", "");
            for p in &partners {
                println!(
                    "{:<6} {:<20} {:<6} {:<16} {:<10} {:<6}",
                    p.id,
                    p.name,
                    p.qualifier,
                    p.identifier,
                    p.direction,
                    if p.active { "yes" } else { "no" },
                );
            }
        }
    }

    Ok(())
}

/// Parse `--add NAME QUALIFIER ID` from args.
fn parse_add(args: &[String]) -> Option<(String, String, String)> {
    for (i, arg) in args.iter().enumerate() {
        if arg == "--add" {
            let name = args.get(i + 1)?.clone();
            let qualifier = args.get(i + 2)?.clone();
            let identifier = args.get(i + 3)?.clone();
            return Some((name, qualifier, identifier));
        }
    }
    None
}
