//! 轨迹上传模块（可选，`--features trace-upload` 编译时启用）
//!
//! 从 MAVLink 消息里提取关键遥测，按配置间隔 POST 到指定的 trace URL。
//! **不依赖第三方 HTTP 库**——用 `std::net::TcpStream` 手写 HTTP/1.1 请求。
//!
//! 上传间隔、URL、设备 ID、Token 从环境变量读取（.env 文件）：
//! - `TRACE_URL`：上传地址，如 `http://127.0.0.1:8080/trace`（仅支持 HTTP，不支持 HTTPS）
//! - `TRACE_TOKEN`：Bearer Token（可选）
//! - 设备 ID 自动读取 `/sys/class/net/eth0/address`，取 MAC 最后三组去掉冒号
//! - `TRACE_INTERVAL_SECS`：上传间隔秒数，默认 10
//! - `TRACE_TIMEOUT_SECS`：单次请求超时秒数，默认 30
//!
//! 字段来源：
//! - 经纬度/高度/航向/船速 → GLOBAL_POSITION_INT, VFR_HUD
//! - 横滚/俯仰/偏航 → ATTITUDE
//! - GPS 定位类型/卫星数 → GPS_RAW_INT
//! - 加锁状态 → HEARTBEAT (base_mode)
//! - 电流/电压 → BATTERY_STATUS（如果飞控报）

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use tokio::sync::Mutex;
use tokio::time::{interval_at, Instant as TokioInstant, MissedTickBehavior};

/// 从 MAVLink 消息中提取的遥测数据缓存。
/// 每个字段在对应的 MAVLink 消息到达时被更新。
#[derive(Default, Clone)]
pub struct Telemetry {
    // 位置（GLOBAL_POSITION_INT）
    pub lat: f64,          // 度（已除以 1e7）
    pub lon: f64,          // 度（已除以 1e7）
    pub alt: f32,          // 米（相对海平面）
    pub relative_alt: f32, // 米（相对起飞点）
    pub hdg: u32,          // centi-degrees（除以 100 得到度）
    pub vx: f32,           // m/s
    pub vy: f32,
    pub vz: f32,

    // 船速（VFR_HUD）
    pub groundspeed: f32,  // m/s
    pub climb: f32,        // m/s
    pub throttle: u8,

    // 姿态（ATTITUDE）
    pub roll: f32,   // 弧度
    pub pitch: f32,
    pub yaw: f32,

    // GPS（GPS_RAW_INT）
    pub fix_type: u8,             // 0=none, 2=2D, 3=3D
    pub satellites_visible: u8,

    // 电量（BATTERY_STATUS，如果飞控报）
    pub battery_cv: u16,   // mV
    pub current_ca: i16,   // mA，-1 表示未知

    // 锁定状态（HEARTBEAT）
    pub armed: bool,
    pub system_status: u8, // MAV_STATE_*
    pub custom_mode: u32,

    // 时间戳（ms 自启动）
    pub time_boot_ms: u64,

    // 传感器（来自 sensors 模块的共享读数；未启用对应 feature 时为 None）
    pub temperature: f32,
    pub oil: f32,
    pub oxygen: f32,
    pub ph: f32,
    pub orp: f32,
    pub turbidity: f32,
    pub depth: f32,
    /// 水质等传感器的最新共享读数。上传时优先取这里，None 则回退到上面的字段。
    pub sensors: crate::sensors::SharedSensorData,
}

impl Telemetry {
    /// 构造上传 body 的 form-encoded 字符串。
    pub fn to_trace_body(&self, boat_id: &str) -> String {
        let device_time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();

        // 传感器读数优先（真实探头数据），未启用/未读到则回退到 MAVLink 侧字段（通常 0）。
        // 这样同一份代码在接了探头与没接探头的船上都能跑。
        // 用毒化恢复而非 unwrap：若某线程持锁时 panic 导致 Mutex 中毒，
        // 这里仍取回内层数据继续用（临界区只是字段赋值，无跨操作不变量），
        // 避免轨迹上传任务被级联 panic 挂掉。
        let s = self
            .sensors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let f = |sv: Option<f32>, fb: f32| sv.unwrap_or(fb);
        let oxygen = f(s.dissolved_oxygen, self.oxygen);
        let temp = f(s.water_temp, self.temperature);
        let ph = f(s.ph, self.ph);
        let orp = f(s.orp, self.orp);
        let turbidity = f(s.turbidity, self.turbidity);
        let depth = f(s.depth, self.depth);
        let cdv = f(s.conductivity, 0.0); // 电导率（原误写成 depth，已修）
        let chl = f(s.chlorophyll, 0.0);
        let cod = f(s.cod, 0.0);
        drop(s);

        format!(
            "boatid={boat_id}\
             &heading_cd={hdg}\
             &lat={lat:.7}\
             &lon={lon:.7}\
             &speed_cms={speed:.2}\
             &battery_cv={batt}\
             &current_ca={curr}\
             &oil={oil:.2}\
             &oxygen={oxygen:.2}\
             &temperature={temp:.2}\
             &bga=0.00\
             &NH34=0.00\
             &taskid=0\
             &cdv={cdv:.2}\
             &ph={ph:.2}\
             &X=0.000\
             &Y=0.000\
             &Depth={depth:.2}\
             &Ctmd=0.00\
             &CHL={chl:.2}\
             &Turbidity={turbidity:.2}\
             &Cod={cod:.2}\
             &orp={orp:.2}\
             &taskname=\
             &routename=\
             &taskstatus=0\
             &vq=0.0000\
             &vh=0.0000\
             &sand=0.00\
             &ss=0.00\
             &ws=0.00\
             &length=0.00\
             &Cd=0.000\
             &Pb=0.000\
             &Hg=0.000\
             &Q=0.00\
             &Ag=0.000\
             &Cu=0.000\
             &ox1=7.5\
             &ox2=6\
             &ox3=5\
             &ox4=3\
             &ox5=2\
             &nh1=0.15\
             &nh2=0.5\
             &nh3=1\
             &nh4=1.5\
             &nh5=2\
             &reach=0\
             &type=1\
             &gps_fix={fix}\
             &satellites={sats}\
             &roll={roll:.4}\
             &pitch={pitch:.4}\
             &yaw={yaw:.4}\
             &armed={armed}\
             &climb={climb:.2}\
             &device_time={device_time}",
            hdg = self.hdg,
            lat = self.lat,
            lon = self.lon,
            speed = self.groundspeed,
            batt = self.battery_cv,
            curr = self.current_ca,
            oil = self.oil,
            oxygen = oxygen,
            temp = temp,
            cdv = cdv,
            chl = chl,
            cod = cod,
            depth = depth,
            ph = ph,
            turbidity = turbidity,
            orp = orp,
            fix = self.fix_type,
            sats = self.satellites_visible,
            roll = self.roll,
            pitch = self.pitch,
            yaw = self.yaw,
            armed = if self.armed { "1" } else { "0" },
            climb = self.climb,
        )
    }
}

/// 轨迹上传配置，从环境变量读取。
#[derive(Clone)]
pub struct TraceConfig {
    pub url: String,
    pub token: Option<String>,
    pub boat_id: String,
    pub interval_secs: u64,
    pub timeout_secs: u64,
}

impl Default for TraceConfig {
    fn default() -> Self {
        Self {
            url: std::env::var("TRACE_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:8080/trace".to_string()),
            token: std::env::var("TRACE_TOKEN").ok().filter(|s| !s.is_empty()),
            boat_id: crate::device_id::local_boat_id(),
            interval_secs: std::env::var("TRACE_INTERVAL_SECS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(10),
            timeout_secs: std::env::var("TRACE_TIMEOUT_SECS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(30),
        }
    }
}

impl TraceConfig {
    pub fn load() -> Self {
        let cfg = Self::default();
        log::info!(
            "轨迹上传配置：url={}, boat_id={}, interval={}s, timeout={}s, token={}",
            cfg.url,
            cfg.boat_id,
            cfg.interval_secs,
            cfg.timeout_secs,
            if cfg.token.is_some() { "已设置" } else { "未设置" }
        );
        cfg
    }

    /// 解析 `http://host:port/path` 形式的 URL，返回 (host, port, path)。
    /// 只支持 HTTP（不支持 HTTPS）。
    fn parse_url(url: &str) -> Result<(String, u16, String), String> {
        let url = url.strip_prefix("http://").ok_or_else(|| "仅支持 http:// 开头的 URL（不支持 HTTPS）".to_string())?;
        let (host_port, path) = match url.find('/') {
            Some(i) => (&url[..i], &url[i..]),
            None => (url, "/"),
        };
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), p.parse::<u16>().map_err(|_| "端口格式错误".to_string())?),
            None => (host_port.to_string(), 80),
        };
        Ok((host, port, path.to_string()))
    }
}

/// 轨迹上传器：负责发送 HTTP 请求。
pub struct TraceUploader {
    config: TraceConfig,
    connect_timeout: Duration,
}

impl TraceUploader {
    pub fn new(config: TraceConfig) -> Self {
        Self {
            connect_timeout: Duration::from_secs(config.timeout_secs),
            config,
        }
    }

    /// 发送一次轨迹数据（异步包装，内部用 spawn_blocking 避免阻塞 tokio runtime）。
    pub async fn upload(&self, telemetry: &Telemetry) -> anyhow::Result<()> {
        let config = self.config.clone();
        let body = telemetry.to_trace_body(&config.boat_id);
        let timeout = self.connect_timeout;

        tokio::task::spawn_blocking(move || {
            let result = post_form_blocking(&config, &body, timeout);
            result.map_err(anyhow::Error::msg)
        })
        .await
        .map_err(|e| anyhow::anyhow!("上传任务被取消: {e}"))?
    }
}
/// 阻塞的 HTTP POST 请求（在 spawn_blocking 里执行）。
/// 用 `std::net::TcpStream` 手写 HTTP/1.1，不依赖任何第三方 HTTP 库。
fn post_form_blocking(config: &TraceConfig, body: &str, timeout: Duration) -> Result<(), String> {
    let (host, port, path) = TraceConfig::parse_url(&config.url)?;
    let addr = format!("{host}:{port}")
        .parse::<SocketAddr>()
        .map_err(|e| format!("解析地址 {host}:{port} 失败: {e}"))?;

    // 连接
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| format!("连接 {host}:{port} 失败: {e}"))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| format!("设置读超时失败: {e}"))?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| format!("设置写超时失败: {e}"))?;

    // 构造请求头
    let body_bytes = body.as_bytes();
    let mut req = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Content-Type: application/x-www-form-urlencoded\r\n\
         Content-Length: {}\r\n\
         Accept: */*\r\n\
         Connection: close\r\n",
        body_bytes.len()
    );
    if let Some(token) = &config.token {
        req.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    req.push_str("\r\n");

    // 发送请求
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("写请求头失败: {e}"))?;
    stream
        .write_all(body_bytes)
        .map_err(|e| format!("写请求体失败: {e}"))?;
    stream
        .flush()
        .map_err(|e| format!("flush 失败: {e}"))?;

    // 读取响应
    let mut buf = [0u8; 4096];
    let mut response = Vec::new();
    loop {
        let n = stream
            .read(&mut buf)
            .map_err(|e| format!("读响应失败: {e}"))?;
        if n == 0 {
            break;
        }
        response.extend_from_slice(&buf[..n]);
        // 如果已经读到完整的响应头 + 足够的 body，提前退出
        if let Some(header_end) = find_double_crlf(&response)
            && response.len() >= header_end + 4
        {
            break;
        }
    }

    // 解析状态行
    let response_str = String::from_utf8_lossy(&response);
    let status_line = response_str.lines().next().unwrap_or("");
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    if (200..300).contains(&status_code) {
        Ok(())
    } else {
        let snippet = response_str.chars().take(300).collect::<String>();
        Err(format!("HTTP {status_code}: {snippet}"))
    }
}

/// 找到 `response` 里的 `\r\n\r\n`（响应头结束位置），返回偏移量。
fn find_double_crlf(buf: &[u8]) -> Option<usize> {
    if buf.len() < 4 {
        return None;
    }
    for i in 0..=buf.len() - 4 {
        if &buf[i..i + 4] == b"\r\n\r\n" {
            return Some(i + 4);
        }
    }
    None
}

/// 上传状态计数器（用于观测）。
#[derive(Default)]
pub struct UploadStats {
    pub success: AtomicU64,
    pub failed: AtomicU64,
    pub running: AtomicBool,
}

impl UploadStats {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn record_success(&self) -> u64 {
        self.success.fetch_add(1, Ordering::Relaxed)
    }

    pub fn record_failure(&self) -> u64 {
        self.failed.fetch_add(1, Ordering::Relaxed)
    }
}

/// 周期上传任务：每 `interval_secs` 秒上传一次缓存的遥测。
/// 使用 `Arc<Mutex<Telemetry>>` 共享缓存，由 MAVLink 消息处理侧更新。
pub async fn run_periodic_uploader(
    telemetry: Arc<Mutex<Telemetry>>,
    uploader: Arc<TraceUploader>,
    config: TraceConfig,
    stats: Arc<UploadStats>,
) {
    let interval = Duration::from_secs(config.interval_secs);
    let mut ticker = interval_at(TokioInstant::now() + interval, interval);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);

    stats.running.store(true, Ordering::Relaxed);
    log::info!(
        "轨迹上传任务启动：interval={}s, url={}, boat_id={}",
        config.interval_secs,
        config.url,
        config.boat_id
    );

    loop {
        ticker.tick().await;
        let data = telemetry.lock().await.clone();
        // 如果还没收到任何 GPS 数据（lat/lon 都是 0），跳过
        if data.lat == 0.0 && data.lon == 0.0 && data.time_boot_ms == 0 {
            log::debug!("无遥测数据，跳过上传");
            continue;
        }
        match uploader.upload(&data).await {
            Ok(()) => {
                let n = stats.record_success();
                log::info!(
                    "轨迹上传成功 #{}：lat={:.5}, lon={:.5}, hdg={:.1}°, speed={:.2}m/s, armed={}",
                    n,
                    data.lat,
                    data.lon,
                    data.hdg as f32 / 100.0,
                    data.groundspeed,
                    data.armed
                );
            }
            Err(e) => {
                let n = stats.record_failure();
                log::warn!("轨迹上传失败 #{}: {e}", n);
            }
        }
    }
}
