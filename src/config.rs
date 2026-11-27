//! 集中式配置：统一读取、校验环境变量，避免分散的 `env::var + unwrap`。
//!
//! 约定：
//! - 变量缺失时使用安全默认值；
//! - 变量存在但格式非法时返回错误（启动即失败），不做静默降级，避免线上跑到一半才发现配置错。

use std::env;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub conn_str: String,
    pub web_host: String,
    pub web_port: u16,
    pub mqtt_host: String,
    pub mqtt_port: u16,
    pub mqtt_tls:bool,
    pub mqtt_keep_alive_secs: u64,
    pub mqtt_max_packet_size: u32,
    pub watchdog_exit_secs: u64,
    /// MQTT 用户名（None = 匿名）。生产环境务必配置，避免任意客户端可遥控船只。
    pub mqtt_username: Option<String>,
    /// MQTT 密码（不落日志）。
    pub mqtt_password: Option<String>,
}

fn parse_or<T: std::str::FromStr>(key: &str, default: T) -> Result<T, String>
where
    T::Err: std::fmt::Display,
{
    match env::var(key) {
        Ok(raw) => {
            let raw = raw.trim();
            if raw.is_empty() {
                return Ok(default);
            }
            raw.parse::<T>().map_err(|e| format!("环境变量 {key}={raw:?} 非法: {e}"))
        }
        Err(_) => Ok(default),
    }
}

fn str_or(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

impl AppConfig {
    pub fn load() -> Result<Self, String> {
        let mqtt_tls=parse_or("MQTT_TLS",false)?;
        let cfg = Self {
            conn_str: str_or("MAVLINK_CONN_STR", "udpin:127.0.0.1:23445"),
            web_host: str_or("WEB_HOST", "0.0.0.0"),
            web_port: parse_or("WEB_PORT", 8080)?,
            mqtt_host: str_or("MQTT_HOST", "mqtt.example.com"),
            mqtt_port: parse_or("MQTT_PORT", if mqtt_tls {8883}else{1883})?,
            mqtt_tls,
            mqtt_keep_alive_secs: parse_or("MQTT_KEEP_ALIVE", 5)?,
            mqtt_max_packet_size: parse_or("MQTT_MAX_PACKET_SIZE", 10 * 1024 * 1024u32)?,
            // 默认 60s：MAVLink 静默超过 60s 即退出，交 systemd 重启（串口重试可恢复）。
            // 从未收到过消息时不触发（见 mavlink_silence_ms 返回 None），不会在启动阶段误杀。
            // 设为 0 可关闭。
            watchdog_exit_secs: parse_or("MAVLINK_WATCHDOG_EXIT_SECS", 60)?,
            // 认证凭据：空串视为未配置（匿名连接）。
            mqtt_username: env::var("MQTT_USERNAME").ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()),
            mqtt_password: env::var("MQTT_PASSWORD").ok().filter(|v| !v.is_empty()),
        };
        if cfg.web_port == 0 {
            return Err("WEB_PORT 不能为 0".to_string());
        }
        if cfg.mqtt_port == 0 {
            return Err("MQTT_PORT 不能为 0".to_string());
        }
        if cfg.mqtt_keep_alive_secs == 0 {
            return Err("MQTT_KEEP_ALIVE 不能为 0".to_string());
        }
        Ok(cfg)
    }

    /// 启动时打印生效配置，便于现场排查（绝不包含密码）。
    pub fn log_summary(&self) {
        let auth = if self.mqtt_username.is_some() { "已配置" } else { "匿名(未配置!)" };
        log::info!(
            "生效配置: conn_str={}, web={}:{}, mqtt={}:{}, auth={}, keep_alive={}s, max_packet={}B, watchdog={}s",
            self.conn_str,
            self.web_host,
            self.web_port,
            self.mqtt_host,
            self.mqtt_port,
            auth,
            self.mqtt_keep_alive_secs,
            self.mqtt_max_packet_size,
            self.watchdog_exit_secs,
        );
        if self.mqtt_username.is_none() {
            log::warn!("MQTT 未配置认证（MQTT_USERNAME/MQTT_PASSWORD），任何客户端都可向本设备发布控制命令");
        }
    }
}
