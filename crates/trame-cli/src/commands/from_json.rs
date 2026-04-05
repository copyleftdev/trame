//! Convert JSON back to X12.

use super::read_input;
use trame_transform::json_to_x12;

/// Run the `from-json` command.
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = read_input(args)?;
    let json_str = std::str::from_utf8(&input)?;
    let x12 = json_to_x12(json_str)?;
    std::io::Write::write_all(&mut std::io::stdout(), &x12)?;
    Ok(())
}
