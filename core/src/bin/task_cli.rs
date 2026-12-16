//! Generic task runner for manual verification / scripting.
//! Usage: task_cli <task_id> [request_json]

use devcleaner_core::Engine;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: task_cli <task_id> [request_json]");
        eprintln!("tasks: directory_scan dev_cache installers duplicates trash run_command");
        std::process::exit(2);
    }
    let task_id = &args[1];
    let request = args.get(2).cloned().unwrap_or_else(|| "{}".to_string());
    let engine = Engine::new();
    if let Err(err) = engine.start_json(task_id, &request) {
        eprintln!("start failed: {err}");
        std::process::exit(1);
    }
    let Some(task) = engine.task(task_id) else { std::process::exit(1) };
    let mut progress = 0usize;
    loop {
        let batch = task.poll_wait(100);
        for line in batch.lines() {
            if line.contains("\"type\":\"progress\"") {
                progress += 1;
                if progress % 5 == 0 || progress <= 2 {
                    println!("progress: {line}");
                }
            } else if line.len() > 1200 && std::env::var_os("DEVCLEANER_FULL").is_none() {
                let head_end = line.char_indices().map(|(i, _)| i).take_while(|i| *i <= 500).last().unwrap_or(0);
                let tail_start = line.char_indices().map(|(i, _)| i).rev().take_while(|i| line.len() - *i <= 500).last().unwrap_or(line.len());
                println!("event(len={}): {} ... {} ", line.len(), &line[..head_end], &line[tail_start..]);
            } else {
                println!("event: {line}");
            }
        }
        if !task.running() {
            let tail = task.poll();
            for line in tail.lines() {
                println!("event: {line}");
            }
            break;
        }
    }
    println!("progress_events={progress}");
}
