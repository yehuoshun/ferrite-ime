use std::path::PathBuf;
use std::process::ExitCode;

use ferrite_tsf_windows::registration::{
    describe_text_service, register_text_service, registered_dll_path, unregister_text_service,
};
use ferrite_tsf_windows::TEXT_SERVICE_DLL_NAME;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("describe") => {
            println!("{}", describe_text_service());
            ExitCode::SUCCESS
        }
        Some("status") => match registered_dll_path() {
            Ok(Some(path)) => {
                println!("registered DLL: {}", path.display());
                ExitCode::SUCCESS
            }
            Ok(None) => {
                println!("not registered");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("status failed: {error}");
                ExitCode::FAILURE
            }
        },
        Some("register") => match args.get(1) {
            Some(path) => run_register(PathBuf::from(path)),
            None => match default_dll_path() {
                Ok(path) => run_register(path),
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            },
        },
        Some("unregister") => match unregister_text_service() {
            Ok(()) => {
                println!("unregistered");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("unregister failed: {error}");
                ExitCode::FAILURE
            }
        },
        Some(other) => {
            eprintln!("unknown subcommand: {other}");
            usage();
            ExitCode::from(2)
        }
    }
}

fn run_register(path: PathBuf) -> ExitCode {
    match register_text_service(&path) {
        Ok(()) => {
            println!("registered {}", path.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("register failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn default_dll_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("cannot locate helper executable: {error}"))?;
    let directory = exe
        .parent()
        .ok_or_else(|| "helper executable has no parent directory".to_owned())?;
    let candidate = directory.join(TEXT_SERVICE_DLL_NAME);
    if candidate.is_file() {
        Ok(candidate)
    } else {
        Err(format!(
            "DLL not found next to helper: {}",
            candidate.display()
        ))
    }
}

fn usage() {
    eprintln!("usage: ferrite-ime-register [describe|status|register [dll-path]|unregister]");
}
