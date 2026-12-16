//! Smoke test helper: runs a scan and prints key events.
//! Usage: scan_smoke <root> [--cancel-after-ms N] [--quiet]

use devcleaner_core::{DirectoryScanner, ScanRequest};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: scan_smoke <root> [--cancel-after-ms N] [--quiet]");
        std::process::exit(2);
    }
    let root = args[1].clone();
    let mut cancel_after: Option<u64> = None;
    let mut quiet = false;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--cancel-after-ms" if i + 1 < args.len() => {
                cancel_after = args[i + 1].parse().ok();
                i += 2;
            }
            "--quiet" => {
                quiet = true;
                i += 1;
            }
            _ => i += 1,
        }
    }

    println!(
        "engine={} protected_root={} default_root={}",
        devcleaner_core::engine_version(),
        devcleaner_core::is_protected_path(&root),
        devcleaner_core::default_scan_root()
    );

    let scanner = DirectoryScanner::new();
    let started = Instant::now();
    if !scanner.start_scan(ScanRequest { root, max_depth: 32, ..Default::default() }, None) {
        println!("start failed");
        std::process::exit(1);
    }
    if let Some(ms) = cancel_after {
        std::thread::sleep(Duration::from_millis(ms));
        scanner.cancel_scan();
    }

    let mut progress_events = 0usize;
    let mut acc = String::new();
    loop {
        acc.push_str(&scanner.poll_wait(100));
        while let Some(pos) = acc.find('\n') {
            let line: String = acc.drain(..=pos).collect();
            let line = line.trim_end();
            if line.contains("\"type\":\"progress\"") {
                progress_events += 1;
                if !quiet && progress_events % 5 == 0 {
                    println!("progress: {}", line);
                }
            } else if !quiet || line.contains("\"type\":\"done\"") {
                if line.len() > 500 {
                    println!("event(len={}): {} ...", line.len(), &line[..300]);
                } else {
                    println!("event: {}", line);
                }
            }
        }
        if !scanner.is_running() && acc.trim().is_empty() {
            break;
        }
    }
    println!(
        "progress_events={} total_ms={}",
        progress_events,
        started.elapsed().as_millis()
    );
}
