mod fence;
mod mission_plan;
#[cfg(test)]
mod reliability_tests;
#[cfg(feature = "gpio")]
mod gpio;
#[cfg(feature = "trace-upload")]
mod trace_upload;
mod config;
mod device_id;
mod diag;
mod logger;
mod mqtt_publish;
mod sensors;
mod state;
mod version_info;
use anyhow::Result;
use mavlink::Message as _;
use config::AppConfig;
use diag::DiagState;
use device_id::local_boat_id;
use logger::init_logger;
use mavlink::{
    MavConnection, MavHeader,
    dialects::ardupilotmega::MavMessage,
    error::MessageReadError,
};
#[cfg(feature = "trace-upload")]
use mavlink::dialects::ardupilotmega::MavModeFlag;
use rumqttc::v5::{
    Event,
    mqttbytes::{QoS, v5::Packet},
};
use serde::Deserialize;
use serde_json::json;
use mqtt_publish::{send_mqtt_data, setup_mqtt, shutdown};
use state::DeviceState;
use std::{
    sync::Arc,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::mpsc;
use tokio::task;

use crate::mavlink_actor::{
    MavlinkActor, MavlinkActorMessage, Waypoint, WaypointWrite, heartbeat_message,
    request_streams,
};
mod mavlink_actor;

// 定义不同的消息类型
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
enum Payload {
    #[serde(rename="cancel_operation")]
    CancelOperation,
    #[serde(rename = "get_list")]
    GetList,
    #[serde(rename = "arm")]
    Arm { arm: bool },
    #[serde(rename = "set_mode")]
    SetMode { mode: String },
    #[serde(rename = "set_list")]
    SetList {
        data: Vec<Waypoint>,
        #[serde(default)]
        name: Option<String>,
    },
    #[serde(rename = "clear_list")]
    ClearList,
    /// 指点航行：飞控切 GUIDED 后朝该点开。
    #[serde(rename = "goto")]
    Goto {
        lat: f64,
        lon: f64,
        #[serde(default)]
        alt: f32,
    },
    /// 查询设备诊断状态（飞控/传感器连接情况、运行时长），按需、低频。
    #[serde(rename = "get_status")]
    GetStatus,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 加载 .env 文件
    dotenv::dotenv().ok();
    init_logger();

    #[cfg(feature = "gpio")]
    let _gpio_manager = gpio::init_gpio()?;
    #[cfg(feature = "gpio")]
    log::info!("GPIO系统已启动");
    // 集中式配置：缺失用默认值，非法值直接启动失败（不静默降级）
    let config = AppConfig::load()?;
    config.log_summary();
    let conn_str = config.conn_str.clone();
    let conn_str_clone = conn_str.clone();

    // 启动时打印版本信息（原 HTTP /api/version 已移除——C 版本就无 HTTP 服务，
    // 且无调用方；改为启动打印，省掉整个 web 框架依赖）。
    version_info::print();

    // DJI Cloud API 风格 topic 结构：thing/product/{boat_id}/...
    // boat_id 来自 eth0 MAC 地址最后三组，例如 dc:a6:32:f8:8e:20 -> f88e20。
    let boat_id = local_boat_id();
    let boot_id = format!(
        "{}-{}",
        boat_id,
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
    );
    log::info!("设备 BoatID: {}，boot_id={}（优先 BOAT_ID，否则使用 eth0 MAC）", boat_id, boot_id);

    let (client, mut eventloop) = setup_mqtt(&boat_id, &boot_id, &config)?;
    // 2. 创建消息通道
    // 从 MAVLink 线程到主循环
    let (mavlink_tx, mut mavlink_rx) = mpsc::channel(256);
    // 从主循环到 MAVLink 线程（用于发送命令）
    let (mavlink_actor_tx, mavlink_actor_rx) = mpsc::channel(256);
    let actor_tx_clone = mavlink_actor_tx.clone();
    let state = Arc::new(DeviceState::new(boat_id.clone(), boot_id.clone()));
    // 设备诊断：飞控未连接时主程序保持运行（不再 exit），状态供 get_status 按需查询。
    let diag = Arc::new(DiagState::new());
    let state_for_supervisor = state.clone();
    let diag_for_supervisor = diag.clone();
    let conn_str_for_supervisor = conn_str_clone.clone();
    let runtime_handle = tokio::runtime::Handle::current();
    // 任务事件通道（Actor → MQTT 发布侧）
    let (mission_event_tx, mission_event_rx) = mpsc::channel::<crate::mavlink_actor::MissionEnvelope>(64);
    // MAVLink 子系统后台重试：连上后才 spawn 接收线程 + Actor；
    // 连不上则退避重试，主程序（MQTT 循环）照常运行，可响应 get_status。
    thread::spawn(move || {
        const BACKOFF: &[u64] = &[1, 2, 5, 10, 30];
        let mut i = 0usize;
        let mut actor_rx=Some(mavlink_actor_rx);
        let mut pending_events=std::collections::VecDeque::new();
        let completed_cache=Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));
        loop {
            match mavlink::connect::<MavMessage>(&conn_str_for_supervisor) {
                Ok(mut conn) => {
                    conn.set_protocol_version(mavlink::MavlinkVersion::V2);
                    diag_for_supervisor.note_fc_connected();
                    log::info!("✅ 已连接到飞控: {conn_str_for_supervisor}");
                    let vehicle: Arc<Box<dyn MavConnection<MavMessage> + Send + Sync>> = Arc::new(Box::new(conn));
                    let actor=MavlinkActor::new(vehicle.clone(),mission_event_tx.clone()).with_completion_cache(completed_cache.clone());
                    actor.restore_outbox(std::mem::take(&mut pending_events));
                    let worker=runtime_handle.spawn(actor.run(actor_rx.take().expect("actor receiver")));
                    let result=mavlink_receiver_thread(&vehicle,mavlink_tx.clone(),actor_tx_clone.clone(),state_for_supervisor.clone());
                    state_for_supervisor.last_mavlink_ms.store(0,std::sync::atomic::Ordering::Relaxed);
                    diag_for_supervisor.note_fc_error("飞控连接已断开，正在重连".to_string());
                    log::warn!("飞控接收结束，释放连接后重试: {result:?}");
                    if actor_tx_clone.blocking_send(MavlinkActorMessage::ConnectionLost).is_err(){break;}
                    match runtime_handle.block_on(worker) {
                        Ok(Ok((mut rx,events)))=>{
                            pending_events=events;
                            while let Ok(message)=rx.try_recv(){
                                if let MavlinkActorMessage::Request{id,resource,operation,..}=message {
                                    pending_events.push_back(crate::mavlink_actor::MissionEnvelope {request_id:Some(id),event:crate::mavlink_actor::MissionEvent::Fence(json!({"resource":resource,"operation":operation,"type":"operation_error","error":"飞控连接已断开，排队操作已取消，请重新发起"}))});
                                }
                            }
                            actor_rx=Some(rx);
                        },
                        other=>{log::error!("Actor 无法恢复: {other:?}");break;}
                    }
                    drop(vehicle);
                    thread::sleep(Duration::from_secs(1));
                    i=0;
                }
                Err(e) => {
                    diag_for_supervisor.note_fc_error(e.to_string());
                    let wait = BACKOFF[i.min(BACKOFF.len() - 1)];
                    log::warn!("连接飞控失败（第 {} 次）: {e}，{}s 后重试（主程序保持运行）", i + 1, wait);
                    thread::sleep(Duration::from_secs(wait));
                    i += 1;
                }
            }
        }
    });
    let client_clone = client.clone();
    // 只订阅当前设备的命令，避免误执行其他设备的命令
    client_clone.subscribe(&state.topic_commands, QoS::AtLeastOnce).await?;
    log::info!("已订阅命令 topic: {}", state.topic_commands);

    // 传感器：启动所有已启用（feature 打开）的传感器读取线程。
    // 未启用任何 sensor-* feature 时不 spawn 线程，返回空数据，开销可忽略。
    let sensor_data = sensors::spawn_all();

    // 轨迹上传：共享遥测缓存 + 上传任务（feature-gated）
    #[cfg(feature = "trace-upload")]
    let telemetry_cache_clone: Option<Arc<tokio::sync::Mutex<trace_upload::Telemetry>>> = {
        use tokio::sync::Mutex;
        use trace_upload::{Telemetry, TraceConfig, TraceUploader, UploadStats, run_periodic_uploader};
        let telemetry_cache: Arc<Mutex<Telemetry>> = Arc::new(Mutex::new(Telemetry {
            sensors: sensor_data.clone(),
            ..Telemetry::default()
        }));
        let trace_config = TraceConfig::load();
        let uploader = Arc::new(TraceUploader::new(trace_config.clone()));
        let upload_stats = UploadStats::new();
        let cache_for_uploader = telemetry_cache.clone();
        tokio::spawn(async move {
            run_periodic_uploader(cache_for_uploader, uploader, trace_config, upload_stats).await;
        });
        Some(telemetry_cache.clone())
    };
    #[cfg(not(feature = "trace-upload"))]
    let _telemetry_cache_clone: Option<Arc<tokio::sync::Mutex<()>>> = None;
    // 未启用 trace-upload 时，传感器数据句柄暂无消费者（传感器线程仍独立运行，
    // 供后续 MQTT 状态上报等使用）；显式丢弃避免 unused 告警。
    #[cfg(not(feature = "trace-upload"))]
    let _ = sensor_data;

    let state_for_publish = state.clone();
    let state_for_status = state.clone();
    let state_for_watchdog = state.clone();
    let state_for_mission_publish = state.clone();
    let client_for_mission_publish = client.clone();

    // 任务事件 → MQTT 发布：只转发，不维护任何任务状态。
    let mission_publish_task = task::spawn(async move {
        let state = state_for_mission_publish;
        let mut mission_event_rx = mission_event_rx;
        while let Some(ev) = mission_event_rx.recv().await {
            let request_id=ev.request_id;
            let ev=ev.event;
            use crate::mavlink_actor::MissionEvent;
            let (topic, mut payload) = match ev {
                MissionEvent::Fence(v) => {
                    let topic = if v["type"] == "waypoints_complete" { state.topic_waypoints_list.clone() } else { state.topic_waypoints_upload.clone() };
                    (topic, v)
                }
                MissionEvent::DownloadStart { total } => (
                    state.topic_waypoints_list.clone(),
                    json!({
                        "type": "waypoint_download_start",
                        "total": total,
                        "name": state.mission_name.read().await.clone(),
                    }),
                ),
                MissionEvent::Waypoint { total, wp } => (
                    state.topic_waypoints_list.clone(),
                    json!({
                        "type": "waypoint",
                        "total_count": total,
                        "data": wp,
                    }),
                ),
                MissionEvent::DownloadComplete { waypoints } => {
                    let route_type=if waypoints.iter().any(|p|p.action!="none" || p.speed_m_s.is_some()){"task"}else{"route"};
                    // 完成消息原样返回飞控的全部任务项，不在后端猜测或过滤 0,0。
                    let count = waypoints.len();
                    log::info!("航点下载完成，共 {count} 个");
                    (
                        state.topic_waypoints_list.clone(),
                        json!({
                            "type": "waypoints_complete",
                            "count": count,
                            "name": state.mission_name.read().await.clone(),
                            "waypoints": waypoints,
                            "route_type":route_type,
                        }),
                    )
                }
                MissionEvent::UploadProgress { seq } => (
                    state.topic_waypoints_upload.clone(),
                    serde_json::to_value(WaypointWrite { seq }).unwrap_or_default(),
                ),
                MissionEvent::UploadComplete => {
                    log::info!("航点上传完成");
                    (
                        state.topic_waypoints_upload.clone(),
                        json!({
                            "type": "upload_complete",
                            "data": "航线写入完成",
                            "name": state.mission_name.read().await.clone(),
                        }),
                    )
                }
                MissionEvent::ClearComplete => {
                    log::info!("航线清除完成");
                    (state.topic_waypoints_upload.clone(), json!({ "type": "clear_complete" }))
                }
                // 导航进度：飞控 AUTO 模式跟随航线，这里把当前航点/到达/跑完上报给前端。
                MissionEvent::CurrentWp { seq,business_seq } => (
                    state.topic_waypoints_list.clone(),
                    json!({ "type": "current_wp", "seq": seq,"business_seq":business_seq }),
                ),
                MissionEvent::ArrivedAtWp { seq,business_seq } => {
                    log::info!("到达航点 seq={seq}");
                    (state.topic_waypoints_list.clone(), json!({ "type": "waypoint_reached", "seq": seq,"business_seq":business_seq }))
                }
                MissionEvent::WpCompleted => {
                    log::info!("航线跑完（到达最后一个航点）");
                    (state.topic_waypoints_list.clone(), json!({ "type": "wp_completed" }))
                }
            };
            if let Some(id)=request_id {payload["request_id"]=json!(id);}
            if let Err(e) = client_for_mission_publish
                .publish(topic, QoS::AtLeastOnce, false, serde_json::to_vec(&payload).unwrap_or_default())
                .await
            {
                log::error!("MQTT 发布任务事件失败: {e}");
            }
        }
    });

    let publish_task = task::spawn(async move {
        let state = state_for_publish;
        while let Some((header, msg, received_at)) = mavlink_rx.recv().await {
            // 横切逻辑：无论消息最终发往哪个 topic，先更新轨迹上传缓存。
            // 与路由解耦，避免新增消息类型时忘记同步缓存（历史上 armed 不更新就是这么来的）。
            #[cfg(feature = "trace-upload")]
            if let Some(cache) = telemetry_cache_clone.as_ref() {
                update_telemetry_cache(cache, &msg).await;
            }

            if !matches!(msg,MavMessage::STATUSTEXT(_)) && (!state.mqtt_connected.load(std::sync::atomic::Ordering::Relaxed) || received_at.elapsed()>Duration::from_millis(500)) {
                state.telemetry_dropped.fetch_add(1,std::sync::atomic::Ordering::Relaxed);continue;
            }
            // MISSION_* 由 MavlinkActor 独占处理（协议状态机的唯一真相源），
            // 结果通过 MissionEvent 通道交给 mission_publish_task 转 MQTT；
            // 这里只忽略，避免重复状态导致前后端不一致。
            let msg_ref = &msg;
            match msg_ref {
                // 旧版 MISSION_REQUEST 为兼容老飞控保留，整条 match 允许 deprecated。
                #[allow(deprecated)]
                MavMessage::MISSION_COUNT(_)
                | MavMessage::MISSION_ITEM_INT(_)
                | MavMessage::MISSION_CLEAR_ALL(_)
                | MavMessage::MISSION_REQUEST(_)
                | MavMessage::MISSION_REQUEST_INT(_)
                | MavMessage::MISSION_ACK(_) => {}
                MavMessage::HEARTBEAT(_) => {
                    if let Err(e) = send_mqtt_data(header, &msg, &client_clone, &state.topic_telemetry).await {
                        log::error!("发送 MQTT 数据失败: {}", e);
                    }
                }

                // STATUSTEXT 发布到 events topic，其他消息发布到 telemetry topic
                _ => {
                    if matches!(msg, MavMessage::STATUSTEXT(_)) {
                        if let Err(e) = send_mqtt_data(header, &msg, &client_clone, &state.topic_events).await
                        {
                            log::error!("发送 events 数据失败: {}", e);
                        }
                    } else {
                        // 发布到 telemetry topic
                        if let Err(e) = send_mqtt_data(header, &msg, &client_clone, &state.topic_telemetry).await
                        {
                            log::error!("发送 MQTT 数据失败: {}", e);
                        }
                    }
                }
            }
        }

        log::warn!("MQTT 发布任务结束");
    });
    let mut retry_count: u32 = 0; // 重试计数器（u32 便于用 saturating_sub）
    // 退避截止时刻：None 表示可以立即 poll；退避期间不 poll eventloop，
    // 让出 CPU 给信号处理，避免原来的内联 sleep 把 select 卡住（最长 60s）。
    let mut next_retry_at: Option<tokio::time::Instant> = None;

    // 每秒检查连接变化，变化立即上报；普通设备心跳仍每 30 秒发送。
    {
        let client_clone_status = client.clone();
        let client_events_status = client.clone();
        tokio::spawn(async move {
            let state = state_for_status;
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            let mut last_status = std::time::Instant::now() - Duration::from_secs(30);
            let mut previous_mavlink = false;
            loop {
                interval.tick().await;
                let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
                let connected = state.mavlink_healthy();
                let changed = connected != previous_mavlink;
                if changed {
                    let event = json!({"type": if connected { "mavlink_connected" } else { "mavlink_disconnected" }, "boat_id": state.boat_id, "boot_id": state.boot_id, "timestamp": now_ms});
                    let _ = client_events_status.publish(state.topic_events.clone(), QoS::AtLeastOnce, false, serde_json::to_vec(&event).unwrap()).await;
                    previous_mavlink = connected;
                }
                if !changed && last_status.elapsed() < Duration::from_secs(30) {continue;}
                last_status = std::time::Instant::now();
                let status_json = json!({
                    "boat_id": state.boat_id,
                    "boot_id": state.boot_id,
                    "state": "heartbeat",
                    "mqtt_connected": true,
                    "mavlink_connected": connected,
                    "timestamp": now_ms
                });
                let _ = client_clone_status
                    .publish(
                        state.topic_status.clone(),
                        QoS::AtLeastOnce,
                        false,
                        serde_json::to_vec(&status_json).unwrap(),
                    )
                    .await;
            }
        });
    }

    // 看门狗：MAVLink 静默超过阈值时主动退出进程，交给外部守护（systemd/supervisor）重启。
    // 默认 0 = 关闭（拔串口时空转重启没有意义）；设为秒数后启用。
    if config.watchdog_exit_secs > 0 {
        let secs = config.watchdog_exit_secs;
        let state_watch = state_for_watchdog;
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(10));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                let Some(silence_ms) = state_watch.mavlink_silence_ms() else {
                    continue; // 尚未收到过任何 MAVLink 消息，留给启动阶段
                };
                if silence_ms >= secs * 1000 {
                    log::error!("看门狗触发：MAVLink 已静默 {}s，超过阈值 {}s，退出进程等待守护拉起", silence_ms / 1000, secs);
                    std::process::exit(2);
                }
            }
        });
    }

    // 处理 MQTT 事件循环（例如收到订阅确认等）
    #[cfg(unix)]
    let mut sigterm = Some(tokio::signal::unix::signal(
        tokio::signal::unix::SignalKind::terminate(),
    )?);
    #[cfg(not(unix))]
    let mut sigterm: Option<()> = None;
    loop {
        tokio::select! {
            event = async {
                match next_retry_at {
                    // 退避窗口内不驱动 eventloop，直接挂起等待
                    Some(deadline) if tokio::time::Instant::now() < deadline => std::future::pending().await,
                    _ => eventloop.poll().await,
                }
            } => {
                match event {
                    Ok(Event::Incoming(Packet::Publish(publish))) => {
                        // 精确匹配命令 topic，避免 `thing/product/x/commands` 之外的
                        // 任意后缀 topic（例如自定义扩展）被误当作命令执行。
                        let topic_str = String::from_utf8_lossy(&publish.topic).to_string();
                        if topic_str == state.topic_commands {
                            if publish.payload.len()>128*1024 {log::warn!("命令体超过 128KiB，已拒绝");continue;}
                            // 一条 MQTT 命令原子进入 Actor，避免 request_id 与命令错配。
                            if publish.retain {log::warn!("拒绝执行 retained 控制命令");continue;}
                            let raw:serde_json::Value=match serde_json::from_slice(&publish.payload){Ok(v)=>v,Err(e)=>{log::warn!("命令 JSON 非法: {e}");continue;}};
                            let operation=raw["type"].as_str().unwrap_or("").to_string();
                            let resource=raw["resource"].as_str().unwrap_or(if matches!(operation.as_str(),"arm"|"set_mode"|"goto"){"control"}else{"mission"}).to_string();
                            let request_id=raw["request_id"].as_str().filter(|v|!v.is_empty() && v.len()<=80).map(str::to_string);
                            let command=if resource=="fence" {Some(MavlinkActorMessage::FenceCommand(raw.clone()))}else {
                                match serde_json::from_value::<Payload>(raw) {
                                    Ok(Payload::GetList)=>Some(MavlinkActorMessage::RequestWaypointList),
                                    Ok(Payload::CancelOperation)=>Some(MavlinkActorMessage::CancelOperation),
                                    Ok(Payload::Arm{arm})=>Some(MavlinkActorMessage::ArmDisarm{arm}),
                                    Ok(Payload::SetMode{mode})=>Some(MavlinkActorMessage::SetMode{mode}),
                                    Ok(Payload::SetList{data,name})=>{*state.mission_name.write().await=name.unwrap_or_default();Some(MavlinkActorMessage::SetWaypointList{waypoints:data})},
                                    Ok(Payload::ClearList)=>Some(MavlinkActorMessage::ClearWaypointList),
                                    Ok(Payload::Goto{lat,lon,alt})=>Some(MavlinkActorMessage::Goto{lat,lon,alt}),
                                    Ok(Payload::GetStatus)=>{
                                        let body=json!({"resource":"mission","operation":"get_status","type":"operation_result","success":true,"request_id":request_id,"data":diag.snapshot(&state.boat_id,&state.boot_id),"telemetry_dropped":state.telemetry_dropped.load(std::sync::atomic::Ordering::Relaxed)});
                                        let _=client.try_publish(state.topic_status.clone(),QoS::AtLeastOnce,false,serde_json::to_vec(&body).unwrap());None
                                    },
                                    Err(e)=>{
                                        let body=json!({"resource":resource,"operation":operation,"type":"operation_error","request_id":request_id,"error":format!("命令参数非法: {e}")});
                                        let _=client.try_publish(state.topic_waypoints_upload.clone(),QoS::AtLeastOnce,false,serde_json::to_vec(&body).unwrap());None
                                    }
                                }
                            };
                            if let Some(command)=command {
                                if !state.mavlink_healthy(){
                                    let body=json!({"resource":resource,"operation":operation,"type":"operation_error","request_id":request_id,"error":"飞控未连接，命令未执行，请连接恢复后重试"});
                                    let _=client.try_publish(state.topic_waypoints_upload.clone(),QoS::AtLeastOnce,false,serde_json::to_vec(&body).unwrap());continue;
                                }
                                let command=if let Some(id)=request_id.clone(){MavlinkActorMessage::Request{id,resource:resource.clone(),operation:operation.clone(),command:Box::new(command)}}else{command};
                                if let Err(e)=mavlink_actor_tx.try_send(command){
                                    let body=json!({"resource":resource,"operation":operation,"type":"operation_error","request_id":request_id,"error":format!("设备命令队列不可用: {e}")});
                                    let _=client.try_publish(state.topic_waypoints_upload.clone(),QoS::AtLeastOnce,false,serde_json::to_vec(&body).unwrap());
                                }
                            }
                        }
                        // 其他 topic 可忽略或处理
                    }

                     Ok(Event::Incoming(Packet::ConnAck(ack))) => {
                        state.mqtt_connected.store(true,std::sync::atomic::Ordering::Relaxed);
                        if ack.session_present {
                            log::info!("MQTT 重连成功，会话继续");
                        } else {
                            log::info!("MQTT 连接成功，新会话开始");
                            // 如果 session 丢失，需要重新订阅主题
                            if let Err(e) = client.subscribe(&state.topic_commands, QoS::AtLeastOnce).await {
                                log::error!("重新订阅失败: {}", e);
                            }
                        }
                        let online_json = json!({
                            "boat_id": state.boat_id,
                            "boot_id": state.boot_id,
                            "state": "online",
                            "reason": "mqtt_connected",
                            "mqtt_connected": true,
                            "mavlink_connected": state.mavlink_healthy(),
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
                                serde_json::to_vec(&online_json).unwrap(),
                            )
                            .await
                        {
                            log::warn!("发布 MQTT online 状态失败: {}", e);
                        }
                        retry_count = 0; // 重置重试计数
                        next_retry_at = None;
                    }
                    Ok(Event::Incoming(other)) => {
                        // 忽略其他类型事件（如 PubAck），或按需记录
                        log::trace!("MQTT 其他事件: {:?}", other);
                    }
                    Ok(Event::Outgoing(_)) => {
                        // 通常忽略 outgoing
                    }

                    Err(e) => {
                        state.mqtt_connected.store(false,std::sync::atomic::Ordering::Relaxed);
                        // 记录错误并无限重试，使用指数退避避免占用过多资源。
                        // 嵌入式环境不允许 MQTT 断线把整个服务带死；飞控遥测不能丢。
                        retry_count += 1;
                        // 1s, 2s, 4s, 8s, 16s, 32s, 60s（上限 60s）
                        let delay = std::cmp::min(1u64 << retry_count.saturating_sub(1), 60);
                        log::error!(
                            "MQTT 事件循环错误: {}. {}s 后重试（第 {} 次）",
                            e, delay, retry_count
                        );
                        // 不在这里 sleep：设置退避截止时刻，让 select 继续响应信号。
                        next_retry_at = Some(tokio::time::Instant::now() + Duration::from_secs(delay));
                    }
                }
            }

            // 退避结束：无需额外动作，下一个循环周期自然恢复 poll
            _ = async {
                match next_retry_at {
                    Some(deadline) => tokio::time::sleep_until(deadline).await,
                    None => std::future::pending().await,
                }
            } => {
                log::debug!("MQTT 退避结束，恢复事件循环");
            }

            _ = tokio::signal::ctrl_c() => {
                log::info!("收到 Ctrl-C，正在关闭...");
                break;
            }
            _ = async {
                #[cfg(unix)]
                {
                    if let Some(signal) = sigterm.as_mut() {
                        signal.recv().await;
                    }
                }
                #[cfg(not(unix))]
                {
                    std::future::pending::<()>().await;
                }
            } => {
                log::info!("收到 SIGTERM，正在关闭...");
                break;
            }
        }
    }
    // 有序关闭：先停生产者，再上报离线并清理遗嘱，最后释放任务。
    // 顺序不能颠倒：若先 abort 任务再上报，publish 队列可能不再被驱动。
    shutdown(&client, &mut eventloop, &state, "shutdown").await;
    publish_task.abort();
    mission_publish_task.abort();
    // Actor 现由后台 MAVLink 重试线程 spawn（runtime_handle），句柄不在 main 作用域；
    // 进程退出时随 runtime 一并结束，无需单独 abort。
    Ok(())
}
/// 从飞控接收消息并发送到通道
fn mavlink_receiver_thread(
    conn: &Arc<Box<dyn MavConnection<MavMessage> + Send + Sync>>,
    tx: mpsc::Sender<(MavHeader, MavMessage,std::time::Instant)>,
    actor_tx: mpsc::Sender<MavlinkActorMessage>,
    state: Arc<DeviceState>,
) -> Result<()> {
    let mut last_heartbeat = std::time::Instant::now();
    let mut last_received=std::time::Instant::now();
    let mut last_forwarded=std::collections::HashMap::<u32,std::time::Instant>::new();
    // 按需读取参数，启动时不再全量拉取参数表。
    // 请求数据流：逐条发送 SET_MESSAGE_INTERVAL 命令，中间留点间隔避免瞬间挤爆串口。
    // send_default 返回 TimedOut 不代表飞控拒绝，只代表本机没收到 ACK；降为 warn，避免误导。
    let streams = request_streams();
    let mut sent_ok = 0;
    let mut sent_warn = 0;
    for stream_msg in streams {
        match conn.send_default(&stream_msg) {
            Ok(_) => sent_ok += 1,
            Err(e) => {
                sent_warn += 1;
                log::warn!("发送数据流请求未确认（可能已发出）: {:?}", e);
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    log::info!("数据流订阅发送完成：成功 {} 条，未确认 {} 条", sent_ok, sent_warn);

    loop {
        if last_received.elapsed()>Duration::from_secs(15){anyhow::bail!("飞控数据静默，重新建立连接");}
        // 1. 定期发送心跳
        if last_heartbeat.elapsed() >= Duration::from_secs(1) {
            if let Err(e) = conn.send_default(&heartbeat_message()) {
                log::error!("心跳发送失败: {:?}", e);
            }
            last_heartbeat = std::time::Instant::now();
        }

        // 2. 接收 MAVLink 消息
        // 用 try_recv 而非 recv：mavlink-core 的串口 recv() 在读超时（串口默认 0ms，非阻塞）
        // 时会把 WouldBlock 吞掉后立刻重试，形成 100% CPU 自旋。
        // 这里改为非阻塞读一次，读不到数据就主动 sleep 让出 CPU。
        match conn.try_recv() {
            Ok((header, msg)) => {
                if header.system_id!=u32::from(crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID) || header.component_id>1 {continue;}
                last_received=std::time::Instant::now();
                state.note_mavlink_message();

                // 按消息类型分流：Actor 只关心 MISSION_*（协议状态机 + 导航跟踪），
                // 遥测类直接由 publish_task 处理。避免每条高频遥测都 clone 双投。
                // 旧版 MISSION_REQUEST 为兼容老飞控保留，整条判断允许 deprecated。
                #[allow(deprecated)]
                let is_mission = matches!(
                    msg,
                    MavMessage::MISSION_COUNT(_)
                        | MavMessage::MISSION_ITEM_INT(_)
                        | MavMessage::MISSION_CLEAR_ALL(_)
                        | MavMessage::MISSION_REQUEST(_)
                        | MavMessage::MISSION_REQUEST_INT(_)
                        | MavMessage::MISSION_ACK(_)
                        | MavMessage::COMMAND_ACK(_)
                        | MavMessage::PARAM_VALUE(_)
                        | MavMessage::HOME_POSITION(_)
                        | MavMessage::FENCE_STATUS(_)
                        | MavMessage::SYS_STATUS(_)
                        | MavMessage::MISSION_CURRENT(_)
                        | MavMessage::MISSION_ITEM_REACHED(_)
                );

                // 协议消息优先，不因 MQTT 遥测队列拥堵阻塞串口读取。
                if is_mission {
                    actor_tx.blocking_send(MavlinkActorMessage::MavlinkMessage(Box::new((header,msg.clone()))))?;
                }
                let id=msg.message_id();
                let high_priority=matches!(msg,MavMessage::STATUSTEXT(_));
                let interval=Duration::from_millis(match id {30=>200,33=>250,0=>1000,_=>500});
                if !high_priority && last_forwarded.get(&id).is_some_and(|last|last.elapsed()<interval){continue;}
                last_forwarded.insert(id,std::time::Instant::now());
                match tx.try_send((header,msg,std::time::Instant::now())) {
                    Ok(())=>{},
                    Err(tokio::sync::mpsc::error::TrySendError::Full(_))=>{state.telemetry_dropped.fetch_add(1,std::sync::atomic::Ordering::Relaxed);},
                    Err(tokio::sync::mpsc::error::TrySendError::Closed(_))=>break,
                }
            }
            Err(MessageReadError::Io(e))
                if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) =>
            {
                // 无数据：主动让出 CPU，避免自旋。1ms 足够覆盖遥测节奏且开销可忽略。
                thread::sleep(Duration::from_millis(1));
            }
            Err(e) => {
                // 链路健康度由 last_mavlink_ms 的静默时长推导，无需单独置位；
                // 这里只记录错误，由 15s 阈值自然判定断链。
                if matches!(&e,MessageReadError::Io(_)){return Err(anyhow::anyhow!("飞控串口 IO 错误: {e:?}"));}
                log::error!("接收 MAVLink 消息失败: {e:?}");
                // 短暂休眠后继续，避免疯狂重试
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
    Ok(())
}


/// 连接飞控串口。上电时飞控 USB 可能还在枚举、稍后才就绪，
// 发送mqtt基础数据
/// 将关键遥测写入轨迹上传缓存（横切关注点，与 MQTT 路由解耦）。
/// 只处理缓存关心的消息类型，其余消息忽略。
#[cfg(feature = "trace-upload")]
async fn update_telemetry_cache(
    cache: &Arc<tokio::sync::Mutex<trace_upload::Telemetry>>,
    msg: &MavMessage,
) {
    let mut c = cache.lock().await;
    match msg {
        MavMessage::GLOBAL_POSITION_INT(d) => {
            c.lat = d.lat as f64 / 1e7;
            c.lon = d.lon as f64 / 1e7;
            c.alt = d.alt as f32 / 1000.0;
            c.relative_alt = d.relative_alt as f32 / 1000.0;
            c.hdg = d.hdg as u32;
            c.vx = d.vx as f32 / 100.0;
            c.vy = d.vy as f32 / 100.0;
            c.vz = d.vz as f32 / 100.0;
            c.time_boot_ms = d.time_boot_ms as u64;
        }
        MavMessage::VFR_HUD(d) => {
            c.groundspeed = d.groundspeed;
            c.climb = d.climb;
            c.throttle = d.throttle as u8;
        }
        MavMessage::ATTITUDE(d) => {
            c.roll = d.roll;
            c.pitch = d.pitch;
            c.yaw = d.yaw;
        }
        MavMessage::GPS_RAW_INT(d) => {
            c.fix_type = d.fix_type as u8;
            c.satellites_visible = d.satellites_visible;
        }
        MavMessage::HEARTBEAT(d) => {
            c.armed = d.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED);
            c.system_status = d.system_status as u8;
            c.custom_mode = d.custom_mode;
        }
        MavMessage::BATTERY_STATUS(d) => {
            c.battery_cv = d.voltages[0];
            c.current_ca = d.current_battery;
        }
        _ => {}
    }
}

