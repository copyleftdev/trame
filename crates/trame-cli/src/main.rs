#![forbid(unsafe_code)]

mod commands;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.len() < 2 {
        print_usage();
        std::process::exit(1);
    }

    let result = match args[1].as_str() {
        "fmt" => commands::fmt::run(&args[2..]),
        "validate" => commands::validate::run(&args[2..]),
        "to-json" => commands::to_json::run(&args[2..]),
        "from-json" => commands::from_json::run(&args[2..]),
        "fake" => commands::fake::run(&args[2..]),
        "info" => commands::info::run(&args[2..]),
        "receive" => commands::receive::run(&args[2..]),
        "status" => commands::status::run(&args[2..]),
        "partners" => commands::partners::run(&args[2..]),
        "audit" => commands::audit::run(&args[2..]),
        "search" => commands::search::run(&args[2..]),
        "help" | "--help" | "-h" => {
            print_usage();
            Ok(())
        }
        "version" | "--version" | "-V" => {
            print_version();
            Ok(())
        }
        other => {
            eprintln!("trame: unknown command '{other}'");
            eprintln!("Run 'trame help' for usage.");
            std::process::exit(1);
        }
    };

    if let Err(e) = result {
        eprintln!("trame: error: {e}");
        std::process::exit(1);
    }
}

fn print_version() {
    println!("trame {}", env!("CARGO_PKG_VERSION"));
}

fn print_usage() {
    println!(
        "trame {} — the X12 EDI Swiss Army knife",
        env!("CARGO_PKG_VERSION")
    );
    println!();
    println!("USAGE:");
    println!("    trame <command> [options] [file]");
    println!();
    println!("COMMANDS:");
    println!("    fmt         Pretty-print X12 (one segment per line)");
    println!("    validate    Validate X12 against implementation guides");
    println!("    to-json     Convert X12 to JSON");
    println!("    from-json   Convert JSON back to X12");
    println!("    fake        Generate fake X12 test data");
    println!("    info        Show interchange/group/transaction summary");
    println!("    receive     Receive and store an X12 interchange");
    println!("    status      Show interchange lifecycle status");
    println!("    partners    Manage trading partners");
    println!("    audit       View audit trail for an interchange");
    println!("    search      Query stored interchanges");
    println!("    help        Show this help message");
    println!("    version     Show version");
    println!();
    println!("INPUT:");
    println!("    Pass a file path, or pipe via stdin:");
    println!("    trame fmt claim.edi");
    println!("    cat claim.edi | trame fmt");
}
