#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|a| a == "--mcp-stdio") {
        pulse_lib::run_headless_mcp_stdio();
    } else {
        pulse_lib::run();
    }
}
