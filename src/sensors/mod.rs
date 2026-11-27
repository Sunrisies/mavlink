//! 传感器模块：每个传感器一个 cargo feature，未启用的不编译、不打包。
//!
//! 设计要点：
//! - `SensorData` 是所有传感器共享的最新读数，各传感器线程各自更新自己的字段；
//! - 传感器通过串口（udev 别名，如 /dev/sensor0）读取，与 C 版一致；
//! - 依赖 `serialport` 做成 optional，只有启用某个传感器 feature 才拉入；
//! - 未接的传感器不开启对应 feature，二进制里就不会有这块代码。
//!
//! 启用方式（按需选，未用到的别开）：
//!   cargo build --features "trace-upload,sensor-water-quality"

#[cfg(feature = "sensor-water-quality")]
pub mod modbus;
#[cfg(feature = "sensor-water-quality")]
pub mod water_quality;

use std::sync::{Arc, Mutex};

/// 所有传感器共享的最新读数。字段为 Option：None 表示该传感器未启用或尚未读到。
/// 用 Option 而不是 0.0，是为了区分「真读到 0」与「没这个传感器」。
#[derive(Debug, Clone, Default)]
pub struct SensorData {
    // 水质多参数探头（Modbus RTU）
    pub water_temp: Option<f32>,       // 水温
    pub dissolved_oxygen: Option<f32>, // 溶解氧
    pub ph: Option<f32>,
    pub orp: Option<f32>,
    pub turbidity: Option<f32>,        // 浊度
    pub conductivity: Option<f32>,     // 电导率 cdv
    pub cod: Option<f32>,              // 化学需氧量
    pub chlorophyll: Option<f32>,      // 叶绿素
    pub depth: Option<f32>,            // 水深

    /// 最近一次成功读数的 Unix 毫秒时间戳；0 表示从未读到。
    pub updated_ms: u64,
}

pub type SharedSensorData = Arc<Mutex<SensorData>>;

pub fn new_shared() -> SharedSensorData {
    Arc::new(Mutex::new(SensorData::default()))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 启动所有已启用（feature 打开）的传感器读取线程，返回共享数据句柄。
///
/// 新增传感器时：加一个 `#[cfg(feature = "...")]` 分支即可；未启用的分支
/// 在编译期就被剔除，不会进二进制。
pub fn spawn_all() -> SharedSensorData {
    let data = new_shared();

    #[cfg(feature = "sensor-water-quality")]
    water_quality::spawn(data.clone());

    // 未来新增传感器在此追加：
    // #[cfg(feature = "sensor-sand")]
    // sand_meter::spawn(data.clone());
    // #[cfg(feature = "sensor-adcp")]
    // adcp::spawn(data.clone());

    data
}
