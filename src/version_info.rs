//! 版本信息：启动时打印。
//!
//! 用 `env!("CARGO_PKG_VERSION")`——这是 cargo 保证提供的编译期变量，
//! 无需 build script，rust-analyzer 也能正常解析。
//! （原先用 build script 生成的 git_commits.json + `env!("OUT_DIR")`，
//!  但 OUT_DIR 依赖 build script 上下文，静态分析工具会误报，故改用标准变量。）

/// 启动时打印版本号；不阻断启动。
pub fn print() {
    log::info!("版本 {}", env!("CARGO_PKG_VERSION"));
}
