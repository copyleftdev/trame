//! Convert X12 to JSON.

use super::read_input;
use trame_transform::x12_to_json;

/// Run the `to-json` command.
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = read_input(args)?;
    let json = x12_to_json(&input)?;
    println!("{json}");
    Ok(())
}
