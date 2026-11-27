# MQTT Topic 设计文档

## 概述

本系统使用 DJI Cloud API 风格的 MQTT Topic 设计，支持多设备管理。所有 Topic 采用层级结构，包含设备唯一标识（System ID）。

## MQTT Broker 配置

- **地址**: `mqtt.sunrise1024.top`
- **端口**: `1883`
- **协议**: MQTT v5
- **QoS**: 0 (At Most Once) 用于订阅，1 (At Least Once) 用于发布

## Topic 结构

### 命名规则

```
thing/product/{boat_id}/{category}
```

- `boat_id`: 从 `/sys/class/net/eth0/address` 读取 MAC，取最后三组并去掉冒号。例如 `dc:a6:32:f8:8e:20` -> `f88e20`
- `category`: 消息类别（telemetry, events, status, waypoints, commands）

### 上行 Topic（飞控 → 云端/前端）

| Topic | 说明 | 消息类型 | 频率 |
|-------|------|----------|------|
| `thing/product/{id}/telemetry` | 遥测数据 | ATTITUDE, GPS, VFR_HUD 等 | 1-10 Hz |
| `thing/product/{id}/events` | 事件日志 | STATUSTEXT | 按需 |
| `thing/product/{id}/status` | 设备状态 | online/heartbeat | 30s |
| `thing/product/{id}/waypoints/list` | 航点列表 | waypoint_download_start, waypoint, waypoints_complete | 按需 |
| `thing/product/{id}/waypoints/upload` | 航点上传进度 | upload_complete, clear_complete | 按需 |

### 下行 Topic（云端/前端 → 飞控）

| Topic | 说明 | 消息格式 |
|-------|------|----------|
| `thing/product/{id}/commands` | 控制命令 | JSON |

## 消息格式

### 1. 遥测数据（telemetry）

**Topic**: `thing/product/{boat_id}/telemetry`

**消息格式**:
```json
{
  "header": {
    "system_id": 1,
    "component_id": 1,
    "sequence": 78
  },
  "message_type": "VFR_HUD",
  "data": {
    "airspeed": 0.0,
    "alt": 8.25,
    "climb": -0.0,
    "groundspeed": 0.0,
    "heading": 55,
    "throttle": 0,
    "type": "VFR_HUD"
  }
}
```

**常见消息类型**:
- `HEARTBEAT`: 心跳、系统状态、飞行模式
- `ATTITUDE`: 姿态角（滚转、俯仰、偏航）
- `GLOBAL_POSITION_INT`: 全局位置（经纬度、高度）
- `VFR_HUD`: 飞行数据（速度、航向、油门）
- `GPS_RAW_INT`: GPS 原始数据
- `BATTERY_STATUS`: 电池状态

### 2. 事件日志（events）

**Topic**: `thing/product/{boat_id}/events`

**消息格式**:
```json
{
  "header": {
    "system_id": 1,
    "component_id": 1,
    "sequence": 79
  },
  "message_type": "STATUSTEXT",
  "data": {
    "severity": { "type": "MAV_SEVERITY_ERROR" },
    "text": "EKF3 waiting for GPS config data",
    "type": "STATUSTEXT"
  }
}
```

**严重级别**:
- `MAV_SEVERITY_EMERGENCY`: 紧急情况
- `MAV_SEVERITY_ALERT`: 警告
- `MAV_SEVERITY_CRITICAL`: 严重
- `MAV_SEVERITY_ERROR`: 错误
- `MAV_SEVERITY_WARNING`: 警告
- `MAV_SEVERITY_NOTICE`: 通知
- `MAV_SEVERITY_INFO`: 信息
- `MAV_SEVERITY_DEBUG`: 调试

### 3. 设备状态（status）

**Topic**: `thing/product/{boat_id}/status`

**上线消息**（首次连接时）:
```json
{
  "type": "online",
  "system_id": 1,
  "timestamp": 1792733527334
}
```

**心跳消息**（每 30 秒）:
```json
{
  "type": "heartbeat",
  "system_id": 1,
  "timestamp": 1792733557334
}
```

### 4. 航点列表（waypoints/list）

**Topic**: `thing/product/{boat_id}/waypoints/list`

**开始下载**:
```json
{
  "type": "waypoint_download_start",
  "total": 5,
  "name": "航线A"
}
```

**单个航点**:
```json
{
  "type": "waypoint",
  "total_count": 5,
  "data": {
    "seq": 0,
    "lat": 32.188,
    "lon": 119.404,
    "alt": 100
  }
}
```

**下载完成**:
```json
{
  "type": "waypoints_complete",
  "count": 5,
  "name": "航线A",
  "waypoints": [...]
}
```

### 5. 航点上传（waypoints/upload）

**Topic**: `thing/product/{boat_id}/waypoints/upload`

**上传完成**:
```json
{
  "type": "upload_complete",
  "data": "航线写入完成",
  "name": "航线A"
}
```

**清除完成**:
```json
{
  "type": "clear_complete"
}
```

### 6. 控制命令（commands）

**Topic**: `thing/product/{boat_id}/commands`

**获取航点列表**:
```json
{ "type": "get_list" }
```

**解锁/加锁**:
```json
{ "type": "arm", "arm": true }
```

**设置飞行模式**:
```json
{ "type": "set_mode", "mode": "AUTO" }
```

**上传航点列表**:
```json
{
  "type": "set_list",
  "name": "航线A",
  "data": [
    { "seq": 0, "lat": 32.188, "lon": 119.404, "alt": 100 },
    { "seq": 1, "lat": 32.189, "lon": 119.405, "alt": 120 }
  ]
}
```

**清除航点列表**:
```json
{ "type": "clear_list" }
```

## 前端订阅示例

### JavaScript (Paho MQTT)

```javascript
// 订阅遥测数据
client.subscribe("thing/product/f88e20/telemetry", { qos: 0 });

// 订阅事件日志
client.subscribe("thing/product/f88e20/events", { qos: 0 });

// 订阅设备状态
client.subscribe("thing/product/f88e20/status", { qos: 0 });

// 订阅航点列表
client.subscribe("thing/product/f88e20/waypoints/list", { qos: 0 });

// 订阅航点上传进度
client.subscribe("thing/product/f88e20/waypoints/upload", { qos: 0 });

// 发送控制命令
client.publish("thing/product/f88e20/commands", JSON.stringify({
  type: "arm",
  arm: true
}), { qos: 1 });
```

### Python (paho-mqtt)

```python
import paho.mqtt.client as mqtt
import json

client = mqtt.Client()
client.connect("mqtt.sunrise1024.top", 1883, 60)

# 订阅
client.subscribe("thing/product/f88e20/telemetry")
client.subscribe("thing/product/f88e20/events")

# 发布命令
client.publish("thing/product/f88e20/commands", json.dumps({
    "type": "get_list"
}), qos=1)
```

## 多设备支持

Topic 中的 `{boat_id}` 从本机 eth0 MAC 地址生成。支持多设备同时在线：

- 设备 1: `thing/product/1/telemetry`
- 设备 2: `thing/product/2/telemetry`
- 设备 3: `thing/product/3/telemetry`

**通配符订阅**:
```
thing/product/+/telemetry    # 订阅所有设备的遥测
thing/product/#              # 订阅所有设备的所有消息
```

## 注意事项

1. **BoatID 获取时机**: 服务启动时读取 `/sys/class/net/eth0/address`，取 MAC 最后三组并去掉冒号，不依赖飞控 HEARTBEAT
2. **QoS 选择**: 遥测数据使用 QoS 0（允许丢失），控制命令使用 QoS 1（保证送达）
3. **消息大小**: MQTT 包大小限制 10MB，单条消息建议不超过 100KB
4. **重连机制**: 服务会自动重连 MQTT，重连后需要重新订阅

## 变更记录

- **v1.0**: 初始版本，DJI Cloud API 风格 Topic 设计
  - 从 `mavlink/incoming` 改为 `thing/product/{id}/telemetry`
  - 从 `send` 改为 `thing/product/{id}/commands`
  - 新增 `events` topic 用于 STATUSTEXT 日志
  - 新增 `status` topic 用于设备状态上报
  - 航点相关 topic 改为 `thing/product/{id}/waypoints/*`

## 公网中继转发（地面站接入）

除了本地 MQTT 网关，还可选开启一路 UDP 转发，把飞控数据实时推给公网中继服务器，
地面站（Mission Planner/QGC）连该服务器即可获取飞控数据、下发指令。

```text
飞控串口 ──→ Rust 网关
              ├─ 本地处理：MQTT → 公网 broker → Web 前端（结构化 JSON 遥测/指令）
              ├─ HTTP → 轨迹上传服务器
              └─ UDP → 公网中继服务器 ← 地面站（原始 MAVLink，可读可写）
```

### 配置（.env）

```text
SERVER_UDP_HOST=116.62.200.219   # 公网中继服务器 IP；留空=禁用（仅本地 MQTT 模式）
SERVER_UDP_PORT=24550            # UDP 端口
```

启用后启动日志会出现：

```text
公网中继转发已启动: udpout:<host>:<port>，飞控数据将推给服务器，地面站可从服务器获取
服务器→飞控 桥已启动
```

### 工作方式

- **飞控 → 服务器**：接收线程把每条飞控消息转发给服务器（`udpout`，发到固定地址）
- **服务器 → 飞控**：桥线程收服务器回传的地面站指令，转发给飞控串口
- 用已有的 `mavlink` crate（UDP 双向），无需 MAVProxy/mavlink-router 等额外路由进程

未配置 `SERVER_UDP_HOST` 时不影响本地 MQTT 网关功能，仅少这一路转发。
