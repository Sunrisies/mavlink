# 传感器模块设计文档

## 概述

传感器模块用于读取船端外挂传感器（水质探头、测沙仪、ADCP、深度、电池等）的数据，
与 C 版 `boat_v10` 的传感器体系对齐。核心设计目标：

- **可选打包**：每个传感器一个 cargo feature，未使用的传感器不编译、不进二进制；
- **串口别名**：沿用 C 版的 udev 别名（`/dev/sensor0`、`/dev/plc0` 等），接线不变；
- **优雅降级**：传感器未接/读取失败只降级为 warn 日志，不影响主服务运行；
- **真实读数优先**：轨迹上传的水质字段优先取传感器读数，未接探头则回退 0.00，
  同一份代码在接了探头与没接探头的船上都能跑。

## 目录结构

```
src/sensors/
  mod.rs           SensorData 共享读数 + spawn_all() 入口
  modbus.rs        Modbus RTU 主站（CRC16 + 读保持寄存器 + 小端 float 解析）
  water_quality.rs 水质多参数探头（Modbus RTU）
```

`mod.rs` 里的子模块都用 `#[cfg(feature = "...")]` 声明，未启用的在编译期即被剔除。

## Feature 开关

| Feature | 说明 | 依赖 |
|---------|------|------|
| `sensor-water-quality` | 水质多参数探头 | `serialport`（optional） |
| `sensor` | 一键开启全部传感器（后续新增在此累加） | 含上面全部 |

`serialport` 在 `Cargo.toml` 里是 `optional = true`，只有启用某个 `sensor-*` feature
才会拉入编译。未启用任何传感器时，`sensors/mod.rs` 只编译轻量的 `SensorData` 结构体，
不拉串口依赖、不 spawn 线程。

### 编译示例

```bash
# 只要轨迹上传，不要任何传感器（水质字段回退 0.00）
cargo build --features "trace-upload"

# 轨迹上传 + 水质探头
cargo build --features "trace-upload,sensor-water-quality"

# 全开
cargo build --features "trace-upload,sensor"
```

> 注：`serialport` 在 Linux 上依赖系统库 `libudev-dev`。首次启用传感器 feature 前需安装：
> `sudo apt install libudev-dev pkg-config`

## 共享数据结构

所有传感器共享一份 `SensorData`（`Arc<Mutex<SensorData>>`），各传感器线程各自更新
自己的字段。字段用 `Option<f32>`，用于区分「真读到 0」与「没这个传感器」：

```rust
pub struct SensorData {
    pub water_temp: Option<f32>,       // 水温
    pub dissolved_oxygen: Option<f32>, // 溶解氧
    pub ph: Option<f32>,
    pub orp: Option<f32>,
    pub turbidity: Option<f32>,        // 浊度
    pub conductivity: Option<f32>,     // 电导率 cdv
    pub cod: Option<f32>,
    pub chlorophyll: Option<f32>,      // 叶绿素
    pub depth: Option<f32>,            // 水深
    pub updated_ms: u64,               // 最近成功读数的 Unix 毫秒
}
```

## 水质多参数探头（Modbus RTU）

### 硬件协议

对应 C 版 `Vehicle::_read_Cdv`。探头是 Modbus RTU 从站，参数为：

| 项 | 默认值 | 环境变量覆盖 |
|----|--------|--------------|
| 串口 | `/dev/sensor0` | `SENSOR_WQ_PORT` |
| 波特率 | 9600 | `SENSOR_WQ_BAUD` |
| 从站地址 | 0x06 | `SENSOR_WQ_SLAVE` |
| 起始寄存器 | 50 | `SENSOR_WQ_START_REG` |
| 寄存器数量 | 8 | `SENSOR_WQ_REG_COUNT` |
| 读取周期 | 2 秒 | `SENSOR_WQ_PERIOD_SECS` |

请求帧（功能码 0x03，读保持寄存器）：

```
[slave][0x03][start_hi][start_lo][cnt_hi][cnt_lo][crc_lo][crc_hi]
例：06 03 00 32 00 08 E4 74   （从站 6，起始 50，读 8 个寄存器）
```

响应帧数据区共 `8 × 2 = 16` 字节，按**小端 float32** 依次排列（与 C 版
`*(float*)data` 一致，直接按内存字节序解释）。

### 寄存器映射（⚠️ 待按手册核对）

`water_quality.rs` 里的 `PARAM_MAP` 定义各参数的字节偏移。**当前只启用了 C 版
已验证的 `cdv`（电导率，数据区字节偏移 12）**，其余参数需按探头的 Modbus 手册补齐：

```rust
const PARAM_MAP: &[Param] = &[
    Param { key: "cdv", byte_off: 12 }, // 电导率（C 版 _read_Cdv 已验证）
    // 按手册补充，例如：
    // Param { key: "ph",          byte_off: 0 },
    // Param { key: "oxygen",      byte_off: 4 },
    // Param { key: "temperature", byte_off: 8 },
];
```

填入偏移后即自动接入，无需改其它代码。字节偏移 = 该参数在数据区中的起始字节位置
（float32 占 4 字节，所以相邻参数偏移相差 4）。

### 数据流向

传感器线程每 `SENSOR_WQ_PERIOD_SECS` 秒读一次，写入共享 `SensorData`。
轨迹上传 `to_trace_body` 时优先取 `SensorData` 的值；未启用传感器或未读到时，
回退到 MAVLink 侧字段（通常为 0）。

顺带修正了原代码的一个 bug：`cdv`（电导率）之前误用了 `depth`（水深）的值，
现改为读 `conductivity`。

## 新增传感器指南

以「测沙仪」为例：

1. **加 feature**（`Cargo.toml`）：
   ```toml
   sensor-sand = ["dep:serialport"]
   ```
   并在 `sensor = [...]` 里累加 `"sensor-sand"`。

2. **加模块文件** `src/sensors/sand_meter.rs`，实现 `spawn(data: SharedSensorData)`。

3. **在 `mod.rs` 注册**：
   ```rust
   #[cfg(feature = "sensor-sand")]
   pub mod sand_meter;
   ```
   并在 `spawn_all()` 里加：
   ```rust
   #[cfg(feature = "sensor-sand")]
   sand_meter::spawn(data.clone());
   ```

4. **在 `SensorData` 加字段**，在传感器线程里更新。

模式可复用 `water_quality.rs`：串口读取 → 解析 → 写 `SensorData` → sleep 周期。
Modbus 类传感器可直接复用 `modbus.rs`。

## 传感器清单（C 版对照）

| 传感器 | C 版模块 | 接口 | Rust 状态 |
|--------|----------|------|-----------|
| 水质多参数探头 | `vehicle.cpp:_read_Cdv` | Modbus RTU 串口 | ✅ 已实现（寄存器待补） |
| 测沙仪 | SandMeter 系列 | 串口 | 未实现（预留 feature） |
| ADCP 流速 | `adcp.cpp` | 计算模块 | 未实现（预留） |
| 深度 | depth 串口 | 串口 | 未实现（预留） |
| 电池监测 | battery 串口 | 串口 | 部分（MAVLink SYS_STATUS） |
| GPS/INS | `ins.cpp` | 串口 NMEA | 已由飞控 MAVLink 提供 |
| 雷达/RPLidar | `CANThread/radar_deal/avoidrplidar` | CAN/串口 | 未实现（避障用） |
| 4G 模块 | `me909s.cpp` | 串口 AT | 未实现 |

> GPS 数据当前来自飞控 MAVLink（`GPS_RAW_INT`/`GLOBAL_POSITION_INT`），
> 与 C 版的独立 GPS 串口（`ins.cpp`）不同，无需额外接线。

## 运行时行为

- 传感器线程在服务启动时 spawn，独立运行，不阻塞主循环；
- 探头未接时每周期 warn 一次（`水质探头读取失败: No such file or directory`），
  不影响遥测、航点、轨迹上传等主功能；
- 读到的数据实时写入共享结构，轨迹上传下次周期即带上真实值。

## 与轨迹上传的关系

轨迹上传 body 中的水质字段来源优先级：

```text
SensorData（真实探头） > Telemetry 字段（MAVLink 侧，通常 0）
```

字段映射：`oxygen`←溶解氧、`temperature`←水温、`ph`←pH、`orp`←ORP、
`turbidity`←浊度、`depth`←水深、`cdv`←电导率、`CHL`←叶绿素、`Cod`←COD。
