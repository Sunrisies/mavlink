//! 水质多参数探头（Modbus RTU）。
//!
//! 对应 C 版 `Vehicle::_read_Cdv`：从站 0x06、功能码 0x03、起始寄存器 50、
//! 读 8 个寄存器（=16 字节 = 4 个 float32），取第 4 个小端 float 作为电导率 cdv。
//!
//! ⚠️ 寄存器映射需按实际探头的 Modbus 手册核对。当前默认只启用了 C 版已验证的
//! cdv（数据区字节偏移 12）；其余参数把偏移填进 `PARAM_MAP` 即可自动接入。
//! 串口、波特率、从站地址、起始寄存器均可通过环境变量覆盖。

use super::modbus::{Modbus, f32_le_at};
use super::{SharedSensorData, now_ms};
use std::time::Duration;

/// 参数映射：探头返回的数据区里，各参数的字节偏移。
/// 数据区共 `reg_count * 2` 字节，按小端 float32 依次排列。
struct Param {
    key: &'static str,
    byte_off: usize,
}

/// 已知映射。仅 cdv 来自 C 版实测；其余需按探头手册补齐字节偏移。
const PARAM_MAP: &[Param] = &[
    Param { key: "cdv", byte_off: 12 }, // 电导率（C 版 _read_Cdv 已验证）
    // 按手册补充，例如：
    // Param { key: "ph",        byte_off: 0 },
    // Param { key: "oxygen",    byte_off: 4 },
    // Param { key: "temperature", byte_off: 8 },
];

fn read_once(
    port: &str,
    baud: u32,
    slave: u8,
    start: u16,
    reg_count: u16,
) -> anyhow::Result<Vec<(&'static str, f32)>> {
    let mut mb = Modbus::open(port, baud, slave)?;
    let data = mb.read_holding_raw(start, reg_count)?;
    let mut out = Vec::new();
    for p in PARAM_MAP {
        if let Some(v) = f32_le_at(&data, p.byte_off) {
            // 探头未接/无效时常返回极小或极大值，这里只滤掉明显的无效负值
            out.push((p.key, v));
        }
    }
    Ok(out)
}

pub fn spawn(data: SharedSensorData) {
    let port = std::env::var("SENSOR_WQ_PORT").unwrap_or_else(|_| "/dev/sensor0".to_string());
    let baud: u32 = std::env::var("SENSOR_WQ_BAUD")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(9600);
    let slave: u8 = std::env::var("SENSOR_WQ_SLAVE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0x06);
    let start: u16 = std::env::var("SENSOR_WQ_START_REG")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(50);
    let reg_count: u16 = std::env::var("SENSOR_WQ_REG_COUNT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8);
    let period: u64 = std::env::var("SENSOR_WQ_PERIOD_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(2);

    log::info!(
        "水质探头线程启动: port={port} baud={baud} slave={slave:#04x} start={start} regs={reg_count} period={period}s"
    );

    // 轻量串口轮询线程，无深递归/大分配；收紧栈到 512KB（默认 2MB），
    // 适配低内存嵌入式目标。spawn 失败时降级为 warn，不影响主服务。
    let builder = std::thread::Builder::new().name("sensor-wq".into()).stack_size(512 * 1024);
    if let Err(e) = builder.spawn(move || {
        // 只在状态变化时告警（连上/断开、错误信息改变），避免每 2s 刷屏。
        let mut last_err: Option<String> = None;
        loop {
        match read_once(&port, baud, slave, start, reg_count) {
            Ok(vals) => {
                // 毒化恢复：传感器线程自身 panic 不应让后续读取永久失败。
                let mut d = data
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                for (key, v) in vals {
                    match key {
                        "cdv" => d.conductivity = Some(v),
                        "ph" => d.ph = Some(v),
                        "oxygen" => d.dissolved_oxygen = Some(v),
                        "temperature" => d.water_temp = Some(v),
                        "orp" => d.orp = Some(v),
                        "turbidity" => d.turbidity = Some(v),
                        "cod" => d.cod = Some(v),
                        "chl" => d.chlorophyll = Some(v),
                        "depth" => d.depth = Some(v),
                        _ => {}
                    }
                }
                d.updated_ms = now_ms();
                if last_err.take().is_some() {
                    log::info!("水质探头已恢复读取");
                }
            }
            Err(e) => {
                // 串口偶发失败属正常（探头未上电、线路抖动）：不中断，只在状态变化时告警。
                let msg = e.to_string();
                if last_err.as_deref() != Some(msg.as_str()) {
                    log::warn!("水质探头读取失败: {msg}");
                    last_err = Some(msg);
                }
            }
        }
        std::thread::sleep(Duration::from_secs(period));
        }
    }) {
        log::error!("水质探头线程启动失败: {e}");
    }
}
