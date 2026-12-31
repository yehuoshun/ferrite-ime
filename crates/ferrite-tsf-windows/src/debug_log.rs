#![cfg(all(windows, feature = "com"))]

//! 临时诊断日志：仅在设置 `FERRITE_DEBUG_LOG` 环境变量时写入文件。

use std::io::Write;

pub(crate) fn log(message: &str) {
    let Some(path) = std::env::var_os("FERRITE_DEBUG_LOG") else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{message}");
    }
}
