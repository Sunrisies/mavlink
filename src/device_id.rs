//! 本机设备 ID：eth0 MAC 地址最后三组去掉冒号。

use std::fs;

/// 从 `/sys/class/net/eth0/address` 生成设备 ID。
/// 例如 `dc:a6:32:f8:8e:20` -> `f88e20`。
pub fn local_boat_id() -> String {
    fs::read_to_string("/sys/class/net/eth0/address")
        .ok()
        .and_then(|mac| {
            let octets: Vec<&str> = mac.trim().split(':').collect();
            (octets.len() == 6).then(|| octets[3..].join(""))
        })
        .filter(|id| id.len() == 6 && id.chars().all(|c| c.is_ascii_hexdigit()))
        .map(|id| id.to_ascii_lowercase())
        .unwrap_or_else(|| {
            log::warn!("无法读取 /sys/class/net/eth0/address，使用 unknown 作为 BoatID");
            "unknown".to_string()
        })
}
