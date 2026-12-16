//! devcleaner_helper: lightweight CLI launched on demand with elevation
//! (Windows UAC `runas` / Linux `pkexec`) to execute an allow-listed plan.
//!
//! Usage: devcleaner_helper <plan.json> <result.json>

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: devcleaner_helper <plan.json> <result.json>");
        std::process::exit(2);
    }
    let code = devcleaner_core::helper::run_helper(
        std::path::Path::new(&args[1]),
        std::path::Path::new(&args[2]),
    );
    std::process::exit(code);
}
