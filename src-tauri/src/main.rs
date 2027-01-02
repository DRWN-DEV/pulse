#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--mcp-stdio") {
        pulse_lib::run_headless_mcp_stdio();
    } else if let Some(idx) = args.iter().position(|a| a == "--voice-eval") {
        let dir = args.get(idx + 1).map(String::as_str).unwrap_or("voice_eval_clips");
        pulse_lib::run_headless_voice_eval(dir);
    } else {
        pulse_lib::run();
    }
}
