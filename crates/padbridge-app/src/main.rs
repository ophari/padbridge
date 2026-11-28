#![forbid(unsafe_code)]

mod cli;
mod gui;
mod installer;
mod logger;
mod mapper;

use std::process::ExitCode;

fn main() -> ExitCode {
    logger::init_default_logger();
    logger::log_info("PadBridge started");
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse_args(&args) {
        Ok(cli::CliCommand::Gui) => {
            if let Err(err) = gui::run_gui() {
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
