use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{install, purge_data, remove_installed_files, status, uninstall_with, InstallManifest};
use crate::InstallerError;

fn temp_dir(name: &str) -> PathBuf {
    // 并行测试共用 pid 时目录会互相冲掉，用原子计数保证唯一。
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    // 沙箱与 CI 下系统 %TEMP% 不可写；用仓库内被 .gitignore 覆盖的 tmp/。
    let dir = PathBuf::from("tmp/installer-tests/operations")
        .join(name)
        .join(unique.to_string());
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn package_with_dll_and_helper() -> PathBuf {
    let package = temp_dir("package");
    fs::write(package.join("ferrite_tsf_windows.dll"), b"dll-bytes").expect("write dll");
    fs::write(package.join("ferrite-ime-register.exe"), b"helper").expect("write helper");
    package
}

#[test]
fn install_copies_required_files_and_writes_manifest() {
    let package = package_with_dll_and_helper();
    let target = temp_dir("install");
    let outcome = install(&package, &target).expect("install");
    assert_eq!(
        outcome.files,
        vec![
            PathBuf::from("ferrite_tsf_windows.dll"),
            PathBuf::from("ferrite-ime-register.exe")
        ]
    );
    assert!(target.join("ferrite_tsf_windows.dll").is_file());
    assert!(target.join("ferrite-ime-register.exe").is_file());
    assert!(target.join("install-manifest.txt").is_file());
    let _ = fs::remove_dir_all(&package);
    let _ = fs::remove_dir_all(&target);
}

#[test]
fn install_refuses_package_without_dll() {
    let package = temp_dir("no-dll");
    fs::write(package.join("ferrite-ime-register.exe"), b"helper").expect("write helper");
    let target = temp_dir("install-no-dll");
    let error = install(&package, &target).expect_err("missing dll");
    assert!(matches!(error, crate::InstallerError::MissingPayload(_)));
    assert!(!target.join("install-manifest.txt").exists());
    let _ = fs::remove_dir_all(&package);
    let _ = fs::remove_dir_all(&target);
}

#[test]
fn remove_installed_files_skips_missing_and_keeps_extras() {
    let target = temp_dir("remove");
    fs::create_dir_all(target.join("licenses")).expect("mkdir");
    fs::write(target.join("gone.txt"), b"x").expect("write gone");
    fs::write(target.join("licenses").join("stay.txt"), b"x").expect("write stay");
    let removed = remove_installed_files(
        &target,
        &[PathBuf::from("gone.txt"), PathBuf::from("missing.txt")],
    )
    .expect("remove");
    assert_eq!(removed, vec![PathBuf::from("gone.txt")]);
    assert!(target.join("licenses").join("stay.txt").is_file());
    let _ = fs::remove_dir_all(&target);
}

#[test]
fn status_reports_uninstalled_then_installed() {
    let target = temp_dir("status");
    let report = status(&target).expect("status uninstalled");
    assert!(!report.installed);
    assert!(report.manifest_version.is_none());
    assert!(report.missing_files.is_empty());

    let package = package_with_dll_and_helper();
    install(&package, &target).expect("install");
    let report = status(&target).expect("status installed");
    assert!(report.installed);
    assert_eq!(
        report.manifest_version.as_deref(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert!(report.missing_files.is_empty());

    fs::remove_file(target.join("ferrite-ime-register.exe")).expect("remove file");
    let report = status(&target).expect("status broken");
    assert_eq!(
        report.missing_files,
        vec![PathBuf::from("ferrite-ime-register.exe")]
    );
    let _ = fs::remove_dir_all(&package);
    let _ = fs::remove_dir_all(&target);
}

#[test]
fn purge_data_dry_run_then_execute() {
    let data = temp_dir("purge");
    fs::write(data.join("config.conf"), b"version=1").expect("write config");
    fs::write(data.join("learning.tsv"), b"pinyin\tword\t1").expect("write learning");
    fs::write(data.join("keep.txt"), b"keep").expect("write keep");

    let plan = purge_data(&data, false).expect("dry run");
    assert!(!plan.executed);
    assert_eq!(
        plan.files,
        vec![data.join("config.conf"), data.join("learning.tsv")]
    );
    assert!(data.join("config.conf").is_file());

    let plan = purge_data(&data, true).expect("execute");
    assert!(plan.executed);
    assert!(!data.join("config.conf").is_file());
    assert!(!data.join("learning.tsv").is_file());
    assert!(data.join("keep.txt").is_file());
    let _ = fs::remove_dir_all(&data);
}

#[test]
fn purge_data_on_empty_dir_returns_empty_plan() {
    let data = temp_dir("purge-empty");
    let plan = purge_data(&data, true).expect("execute on empty");
    assert!(plan.executed);
    assert!(plan.files.is_empty());
    let _ = fs::remove_dir_all(&data);
}

#[test]
fn uninstall_aborts_without_deleting_when_unregister_fails() {
    let package = package_with_dll_and_helper();
    let target = temp_dir("uninstall-fail");
    install(&package, &target).expect("install");
    let error = uninstall_with(&target, || {
        Err(InstallerError::Registration("denied".to_owned()))
    })
    .expect_err("unregister failure must fail uninstall");
    assert!(matches!(error, InstallerError::Registration(_)));
    assert!(target.join("ferrite_tsf_windows.dll").is_file());
    assert!(target.join("install-manifest.txt").is_file());
    let _ = fs::remove_dir_all(&package);
    let _ = fs::remove_dir_all(&target);
}

#[test]
fn uninstall_removes_files_and_manifest_when_unregister_succeeds() {
    let package = package_with_dll_and_helper();
    let target = temp_dir("uninstall-ok");
    install(&package, &target).expect("install");
    let outcome = uninstall_with(&target, || Ok(())).expect("uninstall");
    assert!(outcome
        .removed
        .contains(&PathBuf::from("ferrite_tsf_windows.dll")));
    assert!(!target.join("ferrite_tsf_windows.dll").exists());
    assert!(!target.join("install-manifest.txt").exists());
    assert!(!target.exists());
    let _ = fs::remove_dir_all(&package);
}

#[test]
fn manifest_version_matches_crate() {
    let manifest = InstallManifest::new(Vec::new());
    assert_eq!(manifest.version, env!("CARGO_PKG_VERSION"));
}
