// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // CLI commands (`instance list`, `backup`, ...) run and exit before any
    // window is created. Anything else (no args, deep links, `play`) starts the GUI.
    let args: Vec<String> = std::env::args().skip(1).collect();
    match app_lib::cli::run_headless(&args) {
        Some(code) => std::process::exit(code),
        None => app_lib::run(),
    }
}
