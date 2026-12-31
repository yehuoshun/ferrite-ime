use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{collect_payload, copy_payload, REQUIRED_PAYLOAD};

fn temp_dir(name: &str) -> PathBuf {
    // 并行测试共用 pid 时目录会互相冲掉，用原子计数保证唯一。
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    // 沙箱与 CI 下系统 %TEMP% 不可写；用仓库内被 .gitignore 覆盖的 tmp/。
    let dir = PathBuf::from("tmp/installer-tests/payload")
        .join(name)
        .join(unique.to_string());
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn missing_required_payload_fails_with_path() {
    let package = temp_dir("empty");
    let error = collect_payload(&package).expect_err("no payload");
    assert!(
        matches!(error, crate::InstallerError::MissingPayload(path) if path.file_name().expect("name") == REQUIRED_PAYLOAD[0])
    );
    let _ = fs::remove_dir_all(&package);
}

#[test]
fn collect_includes_optional_files_and_licenses() {
    let package = temp_dir("full");
    fs::write(package.join(REQUIRED_PAYLOAD[0]), b"dll").expect("write dll");
    fs::write(package.join(REQUIRED_PAYLOAD[1]), b"helper").expect("write helper");
    fs::write(package.join("README.md"), b"readme").expect("write readme");
    fs::create_dir_all(package.join("licenses")).expect("mkdir licenses");
    fs::write(package.join("licenses").join("jieba-LICENSE.txt"), b"mit").expect("write license");

    let plan = collect_payload(&package).expect("collect");
    let relatives: Vec<_> = plan.iter().map(|(_, relative)| relative.clone()).collect();
    assert!(relatives.contains(&PathBuf::from(REQUIRED_PAYLOAD[0])));
    assert!(relatives.contains(&PathBuf::from(REQUIRED_PAYLOAD[1])));
    assert!(relatives.contains(&PathBuf::from("README.md")));
    assert!(relatives.contains(&PathBuf::from("licenses/jieba-LICENSE.txt")));
    let _ = fs::remove_dir_all(&package);
}

#[test]
fn copy_payload_creates_parent_directories() {
    let package = temp_dir("copy");
    let source = package.join("license.txt");
    fs::write(&source, b"mit").expect("write source");
    let target = package.join("nested").join("licenses").join("license.txt");
    copy_payload(&source, &target).expect("copy");
    assert_eq!(fs::read(&target).expect("read target"), b"mit");
    let _ = fs::remove_dir_all(&package);
}
