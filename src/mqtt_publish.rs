//! MQTT 发布侧：连接建立（含 Last Will）、消息转 JSON 发布、有序退出。
//!
//! 这些函数原先散落在 main.rs，现集中于此，便于单独审阅与测试。
//! 说明：这里的函数不持有任何任务状态，协议状态机在 mavlink_actor.rs。

use crate::config::AppConfig;
use crate::state::DeviceState;
use anyhow::Result;
use mavlink::{
    MavHeader, Message,
    dialects::ardupilotmega::{MavAutopilot, MavMessage, MavModeFlag, MavState, MavType},
};
use rumqttc::v5::{
    AsyncClient, Event, EventLoop, MqttOptions,
    mqttbytes::{QoS, v5::Packet},
};
use serde_json::json;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// MQTT 发布累计丢弃计数（断线/队列满时递增），用于限频日志与观测。
pub static MQTT_PUBLISH_DROPPED: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub async fn send_mqtt_data(
    header: MavHeader,
    msg: &MavMessage,
    client: &AsyncClient,
    topic: &str,
) -> Result<()> {
    // 将 MAVLink 消息转换为前端可理解的 JSON
    let payload = match msg {
        MavMessage::HEARTBEAT(data) => {
            let is_armed = data
                .base_mode
                .contains(MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED);
            let arm_status = if is_armed { "解锁" } else { "加锁" };

            let is_auto = data
                .base_mode
                .contains(MavModeFlag::MAV_MODE_FLAG_AUTO_ENABLED);
            let mode_type = if is_auto { "自动" } else { "手动" };
            let is_standby = !is_armed && !is_auto;

            // 获取飞行模式名称（根据 custom_mode 和 autopilot 类型）
            // ArduPilot 不同固件（Copter/Plane/Rover/Sub）的 custom_mode 编号完全不同，
            // 必须根据 mavtype 选择对应的映射表。默认回退到 ArduCopter 映射。
            let flight_mode_name = match data.autopilot {
                MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA => match data.mavtype {
                    MavType::MAV_TYPE_SURFACE_BOAT => match data.custom_mode {
                        0 => "MANUAL",
                        1 => "ACRO",
                        2 => "ALT_HOLD",
                        3 => "LOITER",
                        4 => "CIRCLE",
                        5 => "STATION",
                        6 => "AUTO",
                        7 => "GUIDED",
                        8 => "RTL",
                        9 => "BALLAST",
                        10 => "SURFACE",
                        11 => "WATER_LINE",
                        12 => "PODIUM",
                        13 => "MOTION",
                        14 => "INITIALIZING",
                        15 => "CRASH",
                        _ => "UNKNOWN",
                    },
                    MavType::MAV_TYPE_GROUND_ROVER => match data.custom_mode {
                        0 => "MANUAL",
                        1 => "ACRO",
                        2 => "STEERING",
                        3 => "SERVO",
                        4 => "HOOK",
                        5 => "LOITER",
                        6 => "AUTO",
                        7 => "RTL",
                        8 => "SMART_RTL",
                        9 => "CIRCLE",
                        10 => "FLOW_HOLD",
                        _ => "UNKNOWN",
                    },
                    // 默认：ArduCopter 映射（四旋翼/多旋翼/共轴直升机等）
                    _ => match data.custom_mode {
                        0 => "MANUAL",
                        1 => "ACRO",
                        3 => "STEERING",
                        4 => "HOLD",
                        5 => "LOITER",
                        6 => "FOLLOW",
                        7 => "SIMPLE",
                        8 => "DOCK",
                        9 => "CIRCLE",
                        10 => "AUTO",
                        11 => "RTL",
                        12 => "SMART_RTL",
                        15 => "GUIDED",
                        16 => "INITIALISING",
                        _ => "UNKNOWN",
                    },
                },
                // 可以添加 PX4 等其他 autopilot 的映射
                _ => "UNKNOWN",
            };

            json!({
                "header": {
                    "system_id": header.system_id,
                    "component_id": header.component_id,
                    "sequence": header.sequence,
                },
                "message_type": "HEARTBEAT",
                "data": {
                    "custom_mode": data.custom_mode,
                    "flight_mode": flight_mode_name,          // 新增：可读模式名称
                    "vehicle_type": match data.mavtype {      // 原来的 mavtype 改名为 vehicle_type
                        MavType::MAV_TYPE_QUADROTOR => "四旋翼",
                        MavType::MAV_TYPE_GROUND_ROVER => "地面车辆",
                        MavType::MAV_TYPE_FIXED_WING => "固定翼",
                        MavType::MAV_TYPE_COAXIAL => "共轴直升机",
                        MavType::MAV_TYPE_SURFACE_BOAT => "水面小车",
                        MavType::MAV_TYPE_SUBMARINE => "潜艇",
                        MavType::MAV_TYPE_GENERIC_MULTIROTOR => "多旋翼",
                        MavType::MAV_TYPE_TRICOPTER => "三旋翼",
                        MavType::MAV_TYPE_HEXAROTOR => "六旋翼",
                        MavType::MAV_TYPE_OCTOROTOR => "八旋翼",
                        MavType::MAV_TYPE_HELICOPTER => "直升机",
                        _ => "未知类型",
                    },
                    "autopilot": format!("{:?}", data.autopilot),
                    "base_mode": {
                        "manual_input_enabled": data.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_MANUAL_INPUT_ENABLED),
                        "custom_mode_enabled": data.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED),
                        "auto_enabled": is_auto,
                        "guided_enabled": data.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_GUIDED_ENABLED),
                        "stabilize_enabled": data.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_STABILIZE_ENABLED),
                        "hil_enabled": data.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_HIL_ENABLED),
                    },
                    "system_status": match data.system_status {
                        MavState::MAV_STATE_UNINIT => "未初始化",
                        MavState::MAV_STATE_BOOT => "启动中",
                        MavState::MAV_STATE_CALIBRATING => "校准中",
                        MavState::MAV_STATE_STANDBY => "待机",
                        MavState::MAV_STATE_ACTIVE => "活动",
                        MavState::MAV_STATE_CRITICAL => "严重故障",
                        MavState::MAV_STATE_EMERGENCY => "紧急状态",
                        _ => "未知状态",
                    },
                    "mavlink_version": data.mavlink_version,
                    "arm_status": arm_status,
                    "is_armed": is_armed,
                    "mode_type": mode_type,
                    "is_auto": is_auto,
                    "is_standby": is_standby,
                }
            })
        }
        MavMessage::GLOBAL_POSITION_INT(data) => {
            json!({
                "header": {
                    "system_id": header.system_id,
                    "component_id": header.component_id,
                    "sequence": header.sequence,
                },
                "message_type": "GLOBAL_POSITION_INT",
                "data": {
                    "time_boot_ms": data.time_boot_ms,
                    "lat": data.lat as f64 / 1e7,
                    "lon": data.lon as f64 / 1e7,
                    "alt": data.alt as f32 / 1000.0,
                    "relative_alt": data.relative_alt as f32 / 1000.0,
                    "vx": data.vx as f32 / 100.0,
                    "vy": data.vy as f32 / 100.0,
                    "vz": data.vz as f32 / 100.0,
                    "hdg": if data.hdg == u16::MAX { None } else { Some(data.hdg as f32 / 100.0) },
                }
            })
        }
        MavMessage::ATTITUDE(data) => {
            json!({
                "header": {
                    "system_id": header.system_id,
                    "component_id": header.component_id,
                    "sequence": header.sequence,
                },
                "message_type": "ATTITUDE",
                "data": {
                    "time_boot_ms": data.time_boot_ms,
                    "roll": data.roll,
                    "pitch": data.pitch,
                    "yaw": data.yaw,
                    "rollspeed": data.rollspeed,
                    "pitchspeed": data.pitchspeed,
                    "yawspeed": data.yawspeed,
                }
            })
        }
        MavMessage::SYS_STATUS(data) => {
            let mut value=serde_json::to_value(data)?;
            let flag=1u32<<20;
            let present=data.onboard_control_sensors_present.bits() & flag != 0;
            value["fence_enabled"]=json!(if present {Some(data.onboard_control_sensors_enabled.bits() & flag != 0)} else {None});
            value["fence_healthy"]=json!(if present {Some(data.onboard_control_sensors_health.bits() & flag != 0)} else {None});
            json!({"header":{"system_id":header.system_id,"component_id":header.component_id,"sequence":header.sequence},"message_type":"SYS_STATUS","data":value})
        }
        MavMessage::STATUSTEXT(data) => {
            json!({
                "header": {"system_id":header.system_id,"component_id":header.component_id,"sequence":header.sequence},
                "message_type":"STATUSTEXT",
                "data": {
                    "severity": data.severity as u8,
                    "text": String::from_utf8_lossy(&*data.text).trim_end_matches('\0'),
                    "id":data.id,
                    "chunk_seq":data.chunk_seq,
                    "complete":data.text.iter().any(|b|*b==0),
                }
            })
        }
        _ => {
            // 对于其他消息类型，使用通用转换
            let data_value = serde_json::to_value(msg)?;
            json!({
                "header": {
                    "system_id": header.system_id,
                    "component_id": header.component_id,
                    "sequence": header.sequence,
                },
                "message_type": msg.message_name(),
                "data": data_value,
            })
        }
    };
    //log::info!("-----------收到 MAVLink 消息: {payload:?},数据");
    let payload_str = serde_json::to_string(&payload).unwrap_or_else(|e| {
        log::error!("序列化 JSON 失败: {e}");
        "{}".to_string()
    });
    let qos=if msg.message_name()=="STATUSTEXT" {QoS::AtLeastOnce}else{QoS::AtMostOnce};
    let result=tokio::time::timeout(Duration::from_millis(200),client
        .publish(
            topic.to_string(),
            qos,
            false,
            payload_str.into_bytes(),
        )
        ).await;
    if !matches!(result,Ok(Ok(()))) {
        // 断线/队列满时发布会失败。逐条 error 会刷屏，这里改为计数 + 限频日志：
        // 每丢 100 条报一次，并报出总量，便于事后统计丢失规模。
        let dropped = MQTT_PUBLISH_DROPPED.fetch_add(1, Ordering::Relaxed) + 1;
        if dropped == 1 || dropped.is_multiple_of(100) {
            log::warn!("MQTT 遥测发布失败或排队超时（累计丢弃 {dropped} 条）");
        } else {
            log::debug!("MQTT 遥测发布失败或排队超时");
        }
    } else {
        // log::info!("已发布消息: {}", msg.message_name());
    }
    Ok(())
}

pub fn setup_mqtt(
    boat_id: &str,
    boot_id: &str,
    config: &AppConfig,
) -> Result<(AsyncClient, EventLoop)> {
    // MQTT 连接选项；Last Will 中带上 boot_id，后端可区分哪次启动断线。
    let client_id = format!("mavlink_forwarder_{boat_id}");
    let status_topic = format!("thing/product/{boat_id}/status");
    let offline_payload = serde_json::json!({
        "boat_id": boat_id,
        "boot_id": boot_id,
        "state": "offline",
        "reason": "unexpected_disconnect",
        "mqtt_connected": false,
    });
    let mut mqtt_opts = MqttOptions::new(client_id, config.mqtt_host.clone(), config.mqtt_port);
    if config.mqtt_tls {mqtt_opts.set_transport(rumqttc::Transport::tls_with_default_config());}
    mqtt_opts.set_keep_alive(Duration::from_secs(config.mqtt_keep_alive_secs));
    // 认证：配置了用户名则带凭据连接，否则匿名。生产环境必须配置，
    // 否则任何能连到 broker 的客户端都能向本设备发布解锁/航行等控制命令。
    if let Some(user) = &config.mqtt_username {
        let pass = config.mqtt_password.clone().unwrap_or_default();
        mqtt_opts.set_credentials(user.clone(), pass);
        log::info!("MQTT 使用账号认证连接: user={user}");
    }
    mqtt_opts.set_last_will(rumqttc::v5::mqttbytes::v5::LastWill::new(
        status_topic,
        serde_json::to_vec(&offline_payload).unwrap_or_default(),
        QoS::AtLeastOnce,
        true,
        None,
    ));
    mqtt_opts.set_max_packet_size(Some(config.mqtt_max_packet_size));
    // 客户端请求队列容量：断线重连期间 publish 会先堆在这里而不是立即失败。
    // 原来是 10，遥测 2-5Hz 下几秒就满并丢数据；256 能覆盖约 1 分钟的断线窗口。
    // 超出容量后 publish 返回错误，由发送侧计数并丢弃（遥测类可丢，实时性优先于完整性）。
    let (client, eventloop) = AsyncClient::new(mqtt_opts, 256);
    Ok((client, eventloop))
}

/// 有序的 MQTT 退出序列：发布 retained offline → 等待 PubAck → DISCONNECT 清除遗嘱 → 冲刷残留事件。
///
/// 为什么需要这个顺序（历史上踩过两个坑）：
/// 1. 主循环退出后没人再驱动 eventloop，只 publish 不 poll 会让 offline 永远发不出去，
///    进程退出后触发 Broker 的 Last Will（unexpected_disconnect）；
/// 2. 若不发 DISCONNECT，即使 offline 发出去了，退出后 Last Will 仍会覆盖 retained 状态。
pub async fn shutdown(
    client: &AsyncClient,
    eventloop: &mut EventLoop,
    state: &DeviceState,
    reason: &str,
) {
    let offline_json = json!({
        "boat_id": state.boat_id,
        "boot_id": state.boot_id,
        "state": "offline",
        "reason": reason,
        "timestamp": SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
    });
    if let Err(e) = client
        .publish(
            state.topic_status.clone(),
            QoS::AtLeastOnce,
            true,
            serde_json::to_vec(&offline_json).unwrap_or_default(),
        )
        .await
    {
        log::warn!("发布 offline 状态失败: {e}");
    }
    // 等待 PubAck（QoS 1 确认）或最多 1 秒。
    let drain_deadline = tokio::time::Instant::now() + Duration::from_secs(1);
    loop {
        tokio::select! {
            result = eventloop.poll() => {
                match result {
                    // Broker 返回的 PUBACK（Incoming）与本地发出的 Outgoing::PubAck 均视为送达确认。
                    Ok(Event::Incoming(Packet::PubAck(_)))
                    | Ok(Event::Outgoing(rumqttc::Outgoing::PubAck(_))) => {
                        log::info!("offline 状态已确认送达 Broker");
                        break;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        log::warn!("等待 offline 确认时 MQTT 错误: {e}");
                        break;
                    }
                }
            }
            _ = tokio::time::sleep_until(drain_deadline) => {
                log::warn!("未在 1 秒内等到 offline 确认，继续发送 DISCONNECT 清除遗嘱兜底");
                break;
            }
        }
    }
    // DISCONNECT 让 Broker 不再触发 Last Will。
    if let Err(e) = client.disconnect().await {
        log::warn!("发送 MQTT DISCONNECT 失败: {e}");
    }
    let flush_deadline = tokio::time::Instant::now() + Duration::from_millis(500);
    loop {
        tokio::select! {
            result = eventloop.poll() => {
                if result.is_err() { break; }
            }
            _ = tokio::time::sleep_until(flush_deadline) => { break; }
        }
    }
}
