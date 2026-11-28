use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use padbridge_core::mapping::{MappingProfile, map_input};
use padbridge_input::{DirectInputManager, PollRate};
use padbridge_xinput::XInputGamepad;

use crate::installer::{DEFAULT_PROXY_DLL_NAME, default_games_list_path, install_to_game_folder};
use crate::mapper::{MapperService, request_stop_external};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliCommand {
    Gui,
    Help,
    Version,
    List,
    Start,
    Stop,
    Install { game_folder: String },
    Test,
}

pub fn parse_args(args: &[String]) -> Result<CliCommand, String> {
    if args.is_empty() {
        return Ok(CliCommand::Gui);
    }

    match args[0].as_str() {
        "help" | "--help" | "-h" => Ok(CliCommand::Help),
        "--version" | "-V" => Ok(CliCommand::Version),
        "list" => {
            if args.len() > 1 {
                return Err(format!("Unexpected argument for 'list': {}", args[1]));
            }
            Ok(CliCommand::List)
        }
        "start" => {
            if args.len() > 1 {
                return Err(format!("Unexpected argument for 'start': {}", args[1]));
            }
            Ok(CliCommand::Start)
        }
        "stop" => {
            if args.len() > 1 {
                return Err(format!("Unexpected argument for 'stop': {}", args[1]));
            }
            Ok(CliCommand::Stop)
        }
        "test" => {
            if args.len() > 1 {
                return Err(format!("Unexpected argument for 'test': {}", args[1]));
            }
            Ok(CliCommand::Test)
        }
        "install" => {
            if args.len() != 3 || args[1] != "--game" || args[2].trim().is_empty() {
                return Err("Usage: padbridge install --game <folder>".to_string());
            }
            Ok(CliCommand::Install {
                game_folder: args[2].clone(),
            })
        }
        other => Err(format!("Unknown command '{other}'")),
    }
}

pub fn print_usage() {
    println!(
        "\
PadBridge {}
Usage:
  padbridge                        Launch Win32 GUI
  padbridge list                   List detected DirectInput controllers
  padbridge start                  Start background shared-memory mapper
  padbridge stop                   Stop a running PadBridge mapper
  padbridge install --game <dir>   Install XInput proxy DLL & profile into game folder
  padbridge test                   Poll 5 live samples from controller 1 through mapper
  padbridge --help                 Show this help
  padbridge --version              Show version

Environment variables:
  PADBRIDGE_START_TAB              Initial GUI tab: devices | calibrate | mapping | games | diagnostics",
        env!("CARGO_PKG_VERSION")
    );
}

fn cli_profiles_dir() -> PathBuf {
    if let Ok(cwd) = std::env::current_dir()
        && cwd.join("profiles").is_dir()
        && cwd.join("Cargo.toml").is_file()
    {
        return cwd.join("profiles");
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        return dir.join("profiles");
    }
    PathBuf::from("profiles")
}

pub fn run_cli(cmd: CliCommand) -> ExitCode {
    match cmd {
        CliCommand::Gui => ExitCode::SUCCESS,
        CliCommand::Help => {
            print_usage();
            ExitCode::SUCCESS
        }
        CliCommand::Version => {
            println!("padbridge {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        CliCommand::List => {
            let mut mgr = DirectInputManager::new();
            if let Err(err) = mgr.refresh_devices(None) {
                eprintln!("DirectInput error: {err}");
                return ExitCode::from(1);
            }
            let devices = mgr.devices();
            if devices.is_empty() {
                println!("No DirectInput game controllers detected.");
                return ExitCode::SUCCESS;
            }
            println!("Detected DirectInput devices ({}):", devices.len());
            for (idx, dev) in devices.iter().enumerate() {
                println!(
                    "  [{}] {} | VID:{:04X} PID:{:04X} | {} btn, {} axes, {} POV, FF:{} | {} | {}",
                    idx + 1,
                    dev.name,
                    dev.vid,
                    dev.pid,
                    dev.button_count,
                    dev.axis_count,
                    dev.pov_count,
                    if dev.supports_ff { "yes" } else { "no" },
                    dev.status.label(),
                    dev.guid
                );
            }
            ExitCode::SUCCESS
        }
        CliCommand::Start => {
            let service = match MapperService::start(cli_profiles_dir(), PollRate::Hz250, None) {
                Ok(svc) => svc,
                Err(err) => {
                    eprintln!("Failed to start mapper: {err}");
                    return ExitCode::from(1);
                }
            };
            thread::sleep(Duration::from_millis(40));
            let tel = service.telemetry();
            println!(
                "PadBridge mapper running at {} Hz ({} active slot(s)). Run 'padbridge stop' to stop.",
                tel.poll_hz, tel.active_slots
            );
            while service.is_running() {
                thread::sleep(Duration::from_millis(100));
            }
            service.stop();
            println!("PadBridge mapper stopped.");
            ExitCode::SUCCESS
        }
        CliCommand::Stop => match request_stop_external() {
            Ok(true) => {
                println!("Stop signal sent to running PadBridge mapper.");
                ExitCode::SUCCESS
            }
            Ok(false) => {
                println!("No active PadBridge mapper found.");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("Failed to stop mapper: {err}");
                ExitCode::from(1)
            }
        },
        CliCommand::Install { game_folder } => {
            println!(
                "Notice (PRD 6.2): UWP/Game Pass unsupported. Online anti-cheat may flag extra DLLs; PadBridge never claims ban safety."
            );
            let profile = MappingProfile::default_generic();
            let games_list = default_games_list_path();
            match install_to_game_folder(
                &PathBuf::from(&game_folder),
                DEFAULT_PROXY_DLL_NAME,
                &profile,
                &games_list,
            ) {
                Ok(entry) => {
                    println!(
                        "Installed {} ({}) into '{}' ({}).",
                        entry.dll_name, entry.arch, entry.folder_path, entry.installed_date
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("Install failed: {err}");
                    ExitCode::from(1)
                }
            }
        }
        CliCommand::Test => {
            let mut mgr = DirectInputManager::new();
            if let Err(err) = mgr.refresh_devices(None) {
                eprintln!("DirectInput error: {err}");
                return ExitCode::from(1);
            }
            let devices = mgr.devices();
            if devices.is_empty() {
                println!("No DirectInput game controllers detected to test.");
                return ExitCode::SUCCESS;
            }
            let profile = MappingProfile::default_generic();
            let interval = PollRate::Hz250.interval();
            println!(
                "Polling 5 live samples from [1] '{}' at {} Hz:",
                devices[0].name,
                PollRate::Hz250.hz()
            );
            for sample in 0..5 {
                let raw = mgr.poll_device(0, None);
                let mapped = map_input(&raw, &profile);
                let xi = XInputGamepad::from(&mapped);
                println!(
                    "  sample={sample} | buttons=0x{:04X} | LT={:>3} RT={:>3} | L=({:>6},{:>6}) R=({:>6},{:>6})",
                    xi.w_buttons,
                    xi.b_left_trigger,
                    xi.b_right_trigger,
                    xi.s_thumb_lx,
                    xi.s_thumb_ly,
                    xi.s_thumb_rx,
                    xi.s_thumb_ry
                );
                thread::sleep(interval);
            }
            ExitCode::SUCCESS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec_args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parses_expected_subcommands() {
        assert_eq!(parse_args(&[]).unwrap(), CliCommand::Gui);
        assert_eq!(
            parse_args(&vec_args(&["--help"])).unwrap(),
            CliCommand::Help
        );
        assert_eq!(
            parse_args(&vec_args(&["--version"])).unwrap(),
            CliCommand::Version
        );
        assert_eq!(parse_args(&vec_args(&["list"])).unwrap(), CliCommand::List);
        assert_eq!(
            parse_args(&vec_args(&["start"])).unwrap(),
            CliCommand::Start
        );
        assert_eq!(parse_args(&vec_args(&["stop"])).unwrap(), CliCommand::Stop);
        assert_eq!(parse_args(&vec_args(&["test"])).unwrap(), CliCommand::Test);
        assert_eq!(
            parse_args(&vec_args(&["install", "--game", "C:\\Games\\Demo"])).unwrap(),
            CliCommand::Install {
                game_folder: "C:\\Games\\Demo".to_string()
            }
        );
    }

    #[test]
    fn rejects_invalid_arguments() {
        assert!(parse_args(&vec_args(&["install"])).is_err());
        assert!(parse_args(&vec_args(&["install", "--game", ""])).is_err());
        assert!(parse_args(&vec_args(&["unknown"])).is_err());
        assert!(parse_args(&vec_args(&["list", "extra"])).is_err());
    }
}
