#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[derive(Debug, Eq, PartialEq)]
enum _LaunchCommand {
    Run { background: bool },
    Activate(u32)
}

fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let command = match _parse_args(&args) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("{error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let result = match command {
        _LaunchCommand::Run { background } => nanika_desktop::run(background),
        _LaunchCommand::Activate(pid) => _activate(pid)
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            if matches!(command, _LaunchCommand::Activate(_)) {
                eprintln!("{error}");
            } else {
                nanika_platform::report_fatal_error(&error);
            }
            std::process::ExitCode::FAILURE
        }
    }
}

fn _parse_args(args: &[std::ffi::OsString]) -> Result<_LaunchCommand, String> {
    match args {
        [] => Ok(_LaunchCommand::Run { background: false }),
        [flag] if flag == "--background" => Ok(_LaunchCommand::Run { background: true }),
        [command, pid] if command == "--activate" => {
            let pid = pid
                .to_str()
                .and_then(|value| value.parse::<u32>().ok())
                .filter(|pid| *pid > 0)
                .ok_or_else(|| {
                    "Usage: nanika-desktop [--background | --activate <pid>]".to_owned()
                })?;
            Ok(_LaunchCommand::Activate(pid))
        }
        _ => Err("Usage: nanika-desktop [--background | --activate <pid>]".to_owned())
    }
}

fn _activate(pid: u32) -> Result<(), String> {
    let paths = nanika_storage::NanikaPaths::discover()
        .ok_or_else(|| "Nanika could not resolve its data directories".to_owned())?;
    nanika_platform::signal_activate(
        nanika_foundation::PROJECT_IDENTITY.bundle_id,
        paths.runtime_root(),
        Some(pid)
    )
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::{_LaunchCommand, _parse_args};

    #[test]
    fn parse_args_handles_run_background_activate_and_invalid_flags() {
        assert_eq!(
            _parse_args(&[]),
            Ok(_LaunchCommand::Run { background: false })
        );
        assert_eq!(
            _parse_args(&[OsString::from("--background")]),
            Ok(_LaunchCommand::Run { background: true })
        );
        assert_eq!(
            _parse_args(&[OsString::from("--activate"), OsString::from("42")]),
            Ok(_LaunchCommand::Activate(42))
        );
        assert!(_parse_args(&[OsString::from("--activate"), OsString::from("0")]).is_err());
        assert!(_parse_args(&[OsString::from("--unknown")]).is_err());
    }
}
