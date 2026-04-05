//! Generate fake X12 test data.

use trame_generate::FakeGenerator;

/// Run the `fake` command.
///
/// Usage: `trame fake <type> [--count N] [--seed S]`
///
/// Types: 837p, 270, 997
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut doc_type: Option<&str> = None;
    let mut count: usize = 1;
    let mut seed: u64 = 42;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--count" | "-n" => {
                i += 1;
                if i >= args.len() {
                    return Err("--count requires a value".into());
                }
                count = args[i].parse().map_err(|_| "invalid count value")?;
            }
            "--seed" | "-s" => {
                i += 1;
                if i >= args.len() {
                    return Err("--seed requires a value".into());
                }
                seed = args[i].parse().map_err(|_| "invalid seed value")?;
            }
            other if !other.starts_with('-') && doc_type.is_none() => {
                doc_type = Some(other);
            }
            other => {
                return Err(format!("unknown argument: {other}").into());
            }
        }
        i += 1;
    }

    let doc_type = doc_type.ok_or("missing document type (837p, 270, 997)")?;

    let mut generator = FakeGenerator::new(seed);

    for _ in 0..count {
        let doc = match doc_type {
            "837p" | "837P" | "837" => generator.fake_837p(3),
            "270" => generator.fake_270(),
            "997" => generator.fake_997(),
            other => {
                return Err(format!(
                    "unknown document type '{other}'. Supported: 837p, 270, 997"
                )
                .into());
            }
        };
        std::io::Write::write_all(&mut std::io::stdout(), &doc)?;
    }

    Ok(())
}
