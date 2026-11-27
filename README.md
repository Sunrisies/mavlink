# MAVLink 服务器

## 配置说明

本项目使用 `.env` 文件来管理配置。在首次运行前，请复制 `.env.example` 文件为 `.env` 并根据需要修改配置：

```bash
cp .env.example .env
```

### 配置项说明

- `MAVLINK_CONN_STR`: MAVLink 连接字符串（默认：`serial:/dev/ttyACM1:57600`）
- `MQTT_HOST`: MQTT 服务器地址（默认：mqtt.example.com）
- `MQTT_PORT`: MQTT 服务器端口（默认：1883）
- `MQTT_KEEP_ALIVE`: MQTT 保活时间（秒，默认：5）
- `MQTT_MAX_PACKET_SIZE`: MQTT 最大数据包大小（字节，默认：10485760）
- `MAVLINK_WATCHDOG_EXIT_SECS`: MAVLink 静默超时后主动退出交给守护重启（秒，0=关闭）

MQTT Topic 采用 DJI Cloud API 风格，由 eth0 MAC 自动生成设备 ID（如 `f88e20`）：

```text
thing/product/{boat_id}/telemetry        遥测
thing/product/{boat_id}/events           飞控事件（STATUSTEXT）
thing/product/{boat_id}/status           设备上下线（online/heartbeat/offline）
thing/product/{boat_id}/waypoints/list   航点读取
thing/product/{boat_id}/waypoints/upload 航点写入进度
thing/product/{boat_id}/commands         控制命令（下行）
```

详见 `docs/MQTT_TOPIC_DESIGN.md`。

轨迹上传（可选 feature `trace-upload`）配置：`TRACE_URL`、`TRACE_TOKEN`、`TRACE_INTERVAL_SECS` 等。

传感器（可选 feature `sensor-*`）配置：`SENSOR_WQ_PORT`、`SENSOR_WQ_BAUD`、`SENSOR_WQ_SLAVE` 等，详见 `docs/SENSOR_MODULE.md`。

## 版本信息

启动时直接打印版本（无需 HTTP 接口）：

```text
INFO 版本 0.1.73
```

## MAVProxy 配置示例

```bash
mavproxy.py --master=/dev/ttyACM0 --baudrate 57600 --out 192.168.31.236:2345 --out 0.0.0.0:14551 --out 0.0.0.0:14550 --out 192.168.31.236:14550 --out 192.168.31.236:14551
```