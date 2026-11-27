//! 本机设备 ID：优先使用 BOAT_ID，否则使用 eth0 MAC 地址。

use std::fs;

/// 从 `/sys/class/net/eth0/address` 生成设备 ID。
/// 例如 `dc:a6:32:f8:8e:20` -> `f88e20`。
pub fn local_boat_id() -> String {
    if let Ok(id) = std::env::var("BOAT_ID") {
        let id = id.trim();
        if !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return id.to_string();
        }
        if !id.is_empty() {
            log::warn!("BOAT_ID 仅支持字母、数字、下划线和连字符，回退到 MAC 设备 ID");
        }
    }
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
