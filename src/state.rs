//! 设备共享状态：跨任务的可变状态集中在一处，避免散落的 Arc 克隆。
//!
//! Topic 在启动时由 BoatID（eth0 MAC）确定后不再变化，因此用普通 String，
//! 不再包 RwLock；只有运行期真正会变的字段才用原子量/RwLock。

use std::sync::atomic::{AtomicU64,AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;

/// MAVLink 静默多久判定飞控断链（毫秒）。
const MAVLINK_SILENCE_LIMIT_MS: u64 = 15_000;

pub struct DeviceState {
    pub boat_id: String,
    pub boot_id: String,
    // Topic（启动后不变）
    pub topic_telemetry: String,
    pub topic_events: String,
    pub topic_status: String,
    pub topic_waypoints_list: String,
    pub topic_waypoints_upload: String,
    pub topic_commands: String,
    // 运行期状态
    pub last_mavlink_ms: AtomicU64,
    pub telemetry_dropped:AtomicU64,
    pub mqtt_connected:AtomicBool,
    pub mission_name: RwLock<String>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

impl DeviceState {
    pub fn new(boat_id: String, boot_id: String) -> Self {
        let prefix = format!("thing/product/{boat_id}");
        Self {
            topic_telemetry: format!("{prefix}/telemetry"),
            topic_events: format!("{prefix}/events"),
            topic_status: format!("{prefix}/status"),
            topic_waypoints_list: format!("{prefix}/waypoints/list"),
            topic_waypoints_upload: format!("{prefix}/waypoints/upload"),
            topic_commands: format!("{prefix}/commands"),
            last_mavlink_ms: AtomicU64::new(0),
            telemetry_dropped:AtomicU64::new(0),
            mqtt_connected:AtomicBool::new(false),
            mission_name: RwLock::new(String::new()),
            boat_id,
            boot_id,
        }
    }

    /// 最近一次收到 MAVLink 消息距今的毫秒数；从未收到过返回 None。
    pub fn mavlink_silence_ms(&self) -> Option<u64> {
        let last = self.last_mavlink_ms.load(Ordering::Relaxed);
        (last > 0).then(|| now_ms().saturating_sub(last))
    }

    /// 飞控链路是否健康：15 秒内收到过 MAVLink 消息。
    pub fn mavlink_healthy(&self) -> bool {
        self.mavlink_silence_ms()
            .is_some_and(|silence| silence < MAVLINK_SILENCE_LIMIT_MS)
    }

    pub fn note_mavlink_message(&self) {
        self.last_mavlink_ms.store(now_ms(), Ordering::Relaxed);
    }
}
