pub mod fake;
pub mod fmt;
pub mod from_json;
pub mod info;
pub mod to_json;
pub mod validate;

/// Read input from a file argument or stdin.
///
/// If the first argument is a path (not starting with `-`), reads the file.
/// Otherwise reads from stdin.
pub fn read_input(args: &[String]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    if let Some(path) = args.first() {
        if path != "-" && !path.starts_with('-') {
            return Ok(std::fs::read(path)?);
        }
    }
    let mut buf = Vec::new();
    std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf)?;
    Ok(buf)
}
