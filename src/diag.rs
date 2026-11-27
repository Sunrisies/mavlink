//! 设备诊断状态：飞控/传感器连接情况，供按需查询（MQTT `get_status`）。
//!
//! 设计：飞控未连接时主程序不退出，而是保持运行并记录诊断状态。
//! 前端/后端需要时发 `get_status` 命令查询（低频、按需），而非设备主动高频推送。

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;

/// 全局诊断状态。飞控连接由后台重试线程更新，其余由各子系统更新。
pub struct DiagState {
    started_at: Instant,
    fc_connected: AtomicBool,
    fc_connect_attempts: AtomicU32,
    fc_last_error: Mutex<Option<String>>,
}

impl DiagState {
    pub fn new() -> Self {
        Self {
            started_at: Instant::now(),
            fc_connected: AtomicBool::new(false),
            fc_connect_attempts: AtomicU32::new(0),
            fc_last_error: Mutex::new(None),
        }
    }

    /// 飞控连接成功。
    pub fn note_fc_connected(&self) {
        self.fc_connected.store(true, Ordering::Relaxed);
        // 清除历史错误，保持状态干净
        if let Ok(mut e) = self.fc_last_error.lock() {
            *e = None;
        }
    }

    /// 记录一次连接失败（后台重试线程调用）。
    pub fn note_fc_error(&self, err: String) {
        self.fc_connect_attempts.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut e) = self.fc_last_error.lock() {
            *e = Some(err);
        }
    }

    pub fn uptime_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    pub fn fc_connected(&self) -> bool {
        self.fc_connected.load(Ordering::Relaxed)
    }

    /// 生成诊断快照（JSON）。低频按需调用，不锁太久。
    pub fn snapshot(&self, boat_id: &str, boot_id: &str) -> serde_json::Value {
        let attempts = self.fc_connect_attempts.load(Ordering::Relaxed);
        let last_error = self
            .fc_last_error
            .lock()
            .map(|e| e.clone())
            .unwrap_or(None);
        serde_json::json!({
            "type": "device_status",
            "boat_id": boat_id,
            "boot_id": boot_id,
            "uptime_secs": self.uptime_secs(),
            "fc": {
                "connected": self.fc_connected(),
                "connect_attempts": attempts,
                "last_error": last_error,
            },
            "timestamp": std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
        })
    }
}
