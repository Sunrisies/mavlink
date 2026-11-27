//! 构建脚本：仅负责 release 模式下自动递增 patch 版本号。
//!
//! 设计说明：
//! - 曾经这里会 `git log` 全量提交并写出 `git_commits.json`（含时间戳），
//!   由 `/api/version` 接口 `include_str!` 消费。接口已移除、改用
//!   `env!("CARGO_PKG_VERSION")`，该 JSON 现已无人消费——故删除，
//!   同时消除两个问题：git 缺失时构建 panic、时间戳导致每次 commit 强制重编。
//! - 所有 IO/解析都用可恢复的错误处理（打 warning 后跳过），不 panic 构建。

use semver::Version;
use std::env;
use std::fs;
use std::path::Path;
use toml_edit::{DocumentMut, value};

fn main() {
    // release 构建默认**不**改写 Cargo.toml（保证构建可复现、不污染仓库）。
    // 需要自动递增版本时显式开启：AUTO_BUMP_VERSION=1 cargo build --release
    // （发布脚本可用它做版本自增，日常/CI 构建不会意外修改源码）。
    let profile = env::var("PROFILE").unwrap_or_else(|_| "debug".to_string());
    let auto_bump = env::var("AUTO_BUMP_VERSION").map(|v| v == "1").unwrap_or(false);
    if profile == "release" && auto_bump {
        bump_patch_version();
    }

    // 只在 Cargo.toml 变化时重跑（版本号改写需要被下次构建感知）。
    // 不再 rerun-if-changed=.git/HEAD：原先每次 commit 都触发 git log 重跑，
    // 并因 JSON 时间戳变化强制重编整个 crate。
    println!("cargo:rerun-if-changed=Cargo.toml");
}

/// 读取并递增 Cargo.toml 的 patch 版本。任何失败都降级为警告，不阻断构建。
fn bump_patch_version() {
    let path = Path::new("Cargo.toml");
    let original = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            println!("cargo:warning=读取 Cargo.toml 失败，跳过版本递增: {e}");
            return;
        }
    };

    let current = match original.parse::<DocumentMut>() {
        Ok(doc) => match doc["package"]["version"].as_str() {
            Some(v) => v.to_string(),
            None => {
                println!("cargo:warning=Cargo.toml 缺少 package.version，跳过版本递增");
                return;
            }
        },
        Err(e) => {
            println!("cargo:warning=解析 Cargo.toml 失败，跳过版本递增: {e}");
            return;
        }
    };

    let mut ver = match Version::parse(&current) {
        Ok(v) => v,
        Err(e) => {
            println!("cargo:warning=版本号 {current:?} 非法（非 semver），跳过版本递增: {e}");
            return;
        }
    };
    ver.patch += 1;
    let new_version = ver.to_string();

    let mut doc = match original.parse::<DocumentMut>() {
        Ok(d) => d,
        Err(e) => {
            println!("cargo:warning=再次解析 Cargo.toml 失败，跳过: {e}");
            return;
        }
    };
    doc["package"]["version"] = value(new_version.clone());

    match fs::write(path, doc.to_string()) {
        Ok(()) => println!("cargo:warning=已将版本从 {current} 更新为 {new_version}"),
        Err(e) => println!("cargo:warning=写入 Cargo.toml 失败，跳过版本递增: {e}"),
    }
}
