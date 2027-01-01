use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::InstallManifest;
use crate::{InstallerError, DLL_FILE_NAME, MANIFEST_FILE_NAME};

fn temp_dir(name: &str) -> PathBuf {
    // 并行测试共用 pid 时目录会互相冲掉，用原子计数保证唯一。
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    // 沙箱与 CI 下系统 %TEMP% 不可写；用仓库内被 .gitignore 覆盖的 tmp/。
    let dir = PathBuf::from("tmp/installer-tests/manifest")
        .join(name)
        .join(unique.to_string());
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn render_and_parse_round_trip() {
    let manifest = InstallManifest::new(vec![
        PathBuf::from("ferrite_tsf_windows.dll"),
        PathBuf::from("licenses/jieba-LICENSE.txt"),
    ]);
    let text = manifest.render();
    assert!(text.starts_with("manifest_version=1\nversion="));
    let parsed = InstallManifest::parse(&text, Path::new("install")).expect("parse");
    assert_eq!(parsed.version, manifest.version);
    assert_eq!(parsed.files, manifest.files);
}

#[test]
fn parse_rejects_absolute_and_parent_paths() {
    let text = "manifest_version=1\nversion=0.1.0\nC:/evil/dll\n";
    let error = InstallManifest::parse(text, Path::new("install")).expect_err("absolute");
    assert!(matches!(error, InstallerError::ManifestCorrupt(_, _)));
    let text = "manifest_version=1\nversion=0.1.0\n../outside/dll\n";
    let error = InstallManifest::parse(text, Path::new("install")).expect_err("parent");
    assert!(matches!(error, InstallerError::ManifestCorrupt(_, _)));
    // Windows 上 `\x` 只有根组件、`C:x` 只有盘符前缀，is_absolute() 为 false，
    // 但 join 到安装目录会指到目录外，必须同样拒绝。
    let text = "manifest_version=1\nversion=0.1.0\n\\outside\\dll\n";
    let error = InstallManifest::parse(text, Path::new("install")).expect_err("rooted");
    assert!(matches!(error, InstallerError::ManifestCorrupt(_, _)));
    let text = "manifest_version=1\nversion=0.1.0\nC:outside\\dll\n";
    let error = InstallManifest::parse(text, Path::new("install")).expect_err("drive-relative");
    assert!(matches!(error, InstallerError::ManifestCorrupt(_, _)));
}

#[test]
fn load_reports_missing_manifest_as_not_installed() {
    let dir = temp_dir("not-installed");
    let error = InstallManifest::load(&dir).expect_err("no manifest");
    assert!(matches!(error, InstallerError::NotInstalled(_)));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_and_load_round_trip_on_disk() {
    let dir = temp_dir("round-trip");
    let manifest = InstallManifest::new(vec![PathBuf::from(DLL_FILE_NAME)]);
    manifest.save(&dir).expect("save");
    let loaded = InstallManifest::load(&dir).expect("load");
    assert_eq!(loaded, manifest);
    assert!(dir.join(MANIFEST_FILE_NAME).is_file());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn parse_reports_missing_version_line() {
    let error = InstallManifest::parse("ferrite_tsf_windows.dll\n", Path::new("install"))
        .expect_err("no version");
    assert!(matches!(error, InstallerError::ManifestCorrupt(_, _)));
}
