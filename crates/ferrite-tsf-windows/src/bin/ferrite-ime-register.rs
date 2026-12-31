use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ferrite_tsf_windows::registration::{
    describe_text_service, preflight_register, register_text_service, registered_dll_path,
    unregister_text_service, RegistrationError,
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
        Some("check") => run_check(args.get(1)),
        Some("register") => run_register(args.get(1)),
        Some("unregister") => run_unregister(),
        Some(other) => {
            eprintln!("unknown subcommand: {other}");
            usage();
            ExitCode::from(2)
        }
    }
}

fn run_check(argument: Option<&String>) -> ExitCode {
    let path = match resolve_dll(argument) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    match preflight_register(&path) {
        Ok(dll) => {
            println!("preflight ok: {}", dll.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            let command = register_command(&path);
            report_failure("preflight", &error, &command);
            ExitCode::FAILURE
        }
    }
}

fn run_register(argument: Option<&String>) -> ExitCode {
    let path = match resolve_dll(argument) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    match register_text_service(&path) {
        Ok(()) => {
            println!("registered {}", path.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            let command = register_command(&path);
            report_failure("register", &error, &command);
            ExitCode::FAILURE
        }
    }
}

fn run_unregister() -> ExitCode {
    match unregister_text_service() {
        Ok(()) => {
            println!("unregistered");
            ExitCode::SUCCESS
        }
        Err(error) => {
            let command = format_command("unregister", None);
            report_failure("unregister", &error, &command);
            ExitCode::FAILURE
        }
    }
}

fn resolve_dll(argument: Option<&String>) -> Result<PathBuf, String> {
    match argument {
        Some(path) => Ok(PathBuf::from(path)),
        None => default_dll_path(),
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

fn report_failure(action: &str, error: &RegistrationError, command: &str) {
    eprintln!("{action} failed: {error}");
    if error.needs_elevation() {
        eprintln!(
            "hint: 此操作需要管理员权限（TSF 注册写入 HKLM\\SOFTWARE\\Microsoft\\CTF\\TIP）。"
        );
        eprintln!("hint: 请在“以管理员身份运行”的 PowerShell 中执行: {command}");
    }
    if error.rolled_back() {
        eprintln!("hint: 已回滚本次写入的 COM 类注册，未留下半注册状态。");
    }
}

fn register_command(path: &Path) -> String {
    let dll = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    format_command("register", Some(&dll))
}

fn format_command(action: &str, dll: Option<&Path>) -> String {
    let exe = std::env::current_exe()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "ferrite-ime-register".to_owned());
    match dll {
        Some(dll) => format!("\"{exe}\" {action} \"{}\"", dll.display()),
        None => format!("\"{exe}\" {action}"),
    }
}

fn usage() {
    eprintln!("usage: ferrite-ime-register [describe|status|check [dll-path]|register [dll-path]|unregister]");
}
