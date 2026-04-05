//! Validate X12 against implementation guides.

use super::read_input;
use trame_schema::Registry;
use trame_validate::error::Severity;
use trame_validate::validate;

/// Run the `validate` command.
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = read_input(args)?;

    // Show filename if provided.
    let label = args
        .first()
        .filter(|a| !a.starts_with('-') && *a != "-")
        .map_or_else(|| "<stdin>".to_string(), Clone::clone);
    eprintln!("Validating: {label}");

    let registry = Registry::new();
    let report = validate(&input, &registry);

    // Print envelope errors.
    for err in &report.envelope_errors {
        let severity_tag = match err.severity {
            Severity::Fatal => "FATAL",
            Severity::Error => "ERROR",
            Severity::Warning => "WARN ",
            Severity::Info => "INFO ",
        };
        eprintln!("  {severity_tag} {}", err.message);
    }

    // Print per-transaction results.
    let mut total_errors = 0usize;
    let mut total_warnings = 0usize;

    for result in &report.transaction_results {
        let errs = result.error_count();
        let warns = result.warning_count();
        total_errors += errs;
        total_warnings += warns;

        if errs == 0 && warns == 0 {
            eprintln!(
                "  ST: {}/{} — OK ({} segments)",
                result.transaction_set_id, result.control_number, result.segment_count
            );
        } else {
            eprintln!(
                "  ST: {}/{} — {} errors, {} warnings",
                result.transaction_set_id, result.control_number, errs, warns
            );
            for err in &result.errors {
                let severity_tag = match err.severity {
                    Severity::Fatal => "FATAL",
                    Severity::Error => "ERROR",
                    Severity::Warning => "WARN ",
                    Severity::Info => "INFO ",
                };
                let seg_info = err
                    .segment_index
                    .map_or_else(String::new, |idx| format!(" [seg {idx}]"));
                eprintln!("    {severity_tag}{seg_info} {:?}: {}", err.kind, err.message);
            }
        }
    }

    // Add envelope-level error/warning counts.
    for err in &report.envelope_errors {
        match err.severity {
            Severity::Error | Severity::Fatal => total_errors += 1,
            Severity::Warning => total_warnings += 1,
            Severity::Info => {}
        }
    }

    eprintln!();
    eprintln!(
        "Summary: {} transaction(s), {} error(s), {} warning(s)",
        report.transaction_results.len(),
        total_errors,
        total_warnings
    );

    if report.is_valid() {
        Ok(())
    } else {
        Err("validation failed".into())
    }
}
