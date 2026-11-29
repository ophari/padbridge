#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod cli;
mod installer;
mod logger;
mod mapper;
mod ui;

use std::process::ExitCode;

fn main() -> ExitCode {
    logger::init_default_logger();
    logger::log_info("PadBridge started");
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        let _ = padbridge_ffi::attach_parent_console();
    }
    match cli::parse_args(&args) {
        Ok(cli::CliCommand::Gui) => {
            if let Err(err) = ui::run_gui() {
                eprintln!("padbridge GUI error: {err}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Ok(cmd) => cli::run_cli(cmd),
        Err(err) => {
            eprintln!("Error: {err}\n");
            cli::print_usage();
            ExitCode::from(2)
        }
    }
}
