//! 安装器 CLI：install / uninstall / status / purge-data。

use std::path::PathBuf;
use std::process::ExitCode;

use ferrite_installer::{
    install, install_dir, purge_data, status, uninstall, user_data_dir, InstallerError,
    INSTALL_DIR_ENV, PURGE_CONFIRM_FLAG,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("help") | Some("--help") | Some("-h") => {
            usage();
            ExitCode::SUCCESS
        }
        Some("install") => run_install(args.get(1), args.get(2)),
        Some("uninstall") => run_uninstall(args.get(1)),
        Some("status") => run_status(args.get(1)),
        Some("purge-data") => run_purge_data(&args[1..]),
        Some(other) => {
            eprintln!("unknown subcommand: {other}");
            usage();
            ExitCode::from(2)
        }
    }
}

fn usage() {
    eprintln!(
        "usage: ferrite-ime-install install [package-dir] [install-dir]|uninstall [install-dir]|status [install-dir]|purge-data [--data-dir <dir>] [{PURGE_CONFIRM_FLAG}]"
    );
    eprintln!("env: {INSTALL_DIR_ENV}=<install-dir>（覆盖安装目录）");
    eprintln!("默认安装目录: {}", install_dir().display());
    eprintln!("默认数据目录: {}", user_data_dir().display());
}

fn resolve_positional_dir(argument: Option<&String>, fallback: PathBuf) -> PathBuf {
    argument.map(PathBuf::from).unwrap_or(fallback)
}

fn run_install(package: Option<&String>, target: Option<&String>) -> ExitCode {
    let package = resolve_positional_dir(package, std::env::current_dir().unwrap_or_default());
    let target = resolve_positional_dir(target, install_dir());
    match install(&package, &target) {
        Ok(outcome) => {
            println!("installed to {}", outcome.install_dir.display());
            for file in &outcome.files {
                println!("  {}", file.display());
            }
            println!("next: run register helper to enable the TSF text service (admin)");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("install failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_uninstall(target: Option<&String>) -> ExitCode {
    let target = resolve_positional_dir(target, install_dir());
    match uninstall(&target) {
        Ok(outcome) => {
            println!(
                "uninstalled from {} (tsf unregistered: {})",
                outcome.install_dir.display(),
                outcome.unregistered
            );
            for file in &outcome.removed {
                println!("  removed {}", file.display());
            }
            println!(
                "note: user data kept at {} (use purge-data to delete)",
                user_data_dir().display()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            report_failure(&error);
            ExitCode::FAILURE
        }
    }
}

fn run_status(target: Option<&String>) -> ExitCode {
    let target = resolve_positional_dir(target, install_dir());
    match status(&target) {
        Ok(report) => {
            println!("install dir: {}", report.install_dir.display());
            println!("installed: {}", report.installed);
            if let Some(version) = &report.manifest_version {
                println!("manifest version: {version}");
            }
            if !report.missing_files.is_empty() {
                for file in &report.missing_files {
                    println!("missing: {}", file.display());
                }
            }
            println!("data dir: {}", report.data_dir.display());
            match &report.registered_dll {
                Some(dll) => println!("registered DLL: {}", dll.display()),
                None => println!("registered DLL: none"),
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            report_failure(&error);
            ExitCode::FAILURE
        }
    }
}

fn run_purge_data(args: &[String]) -> ExitCode {
    let mut data_dir = user_data_dir();
    let mut execute = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--data-dir" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("--data-dir needs a value");
                    return ExitCode::from(2);
                };
                data_dir = PathBuf::from(value);
                index += 2;
            }
            PURGE_CONFIRM_FLAG => {
                execute = true;
                index += 1;
            }
            other => {
                eprintln!("unknown purge-data argument: {other}");
                return ExitCode::from(2);
            }
        }
    }
    match purge_data(&data_dir, execute) {
        Ok(plan) => {
            if plan.executed {
                println!(
                    "purged {} file(s) from {}",
                    plan.files.len(),
                    plan.data_dir.display()
                );
            } else {
                println!("dry run, add {PURGE_CONFIRM_FLAG} to delete:");
            }
            for file in &plan.files {
                println!("  {}", file.display());
            }
            if !plan.executed {
                return ExitCode::from(2);
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            report_failure(&error);
            ExitCode::FAILURE
        }
    }
}

fn report_failure(error: &InstallerError) {
    eprintln!("{error}");
    if matches!(error, InstallerError::Registration(_)) {
        eprintln!("hint: TSF 注册写入 HKLM，需要管理员权限的 PowerShell。");
    }
}
