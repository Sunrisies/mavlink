use anyhow::Result;
use mavlink::dialects::ardupilotmega::MavCmd::{
    MAV_CMD_COMPONENT_ARM_DISARM, MAV_CMD_DO_SET_MODE, MAV_CMD_SET_MESSAGE_INTERVAL,
};
use mavlink::dialects::ardupilotmega::{
    COMMAND_LONG_DATA, MISSION_ITEM_INT_DATA, MISSION_REQUEST_INT_DATA, MISSION_REQUEST_LIST_DATA,
    RoverMode,
};
use mavlink::dialects::ardupilotmega::{MISSION_CLEAR_ALL_DATA, MISSION_COUNT_DATA};
use std::sync::Arc;

use mavlink::{MavConnection, MavHeader, dialects::ardupilotmega::MavMessage};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

// 默认飞控地址。在收到可信 HEARTBEAT 后，后续可由动态发现的地址覆盖。
pub const DEFAULT_TARGET_SYSTEM_ID: u8 = 1;
pub const DEFAULT_TARGET_COMPONENT_ID: u8 = 0;
// 现代 ArduPilot 的飞控组件号是 0；旧版可能为 1。之前用 1 时 MISSION/COMMAND 命令也能接收，
// 但 SET_MESSAGE_INTERVAL 严格校验，用错组件号会默默拒绝。

// 定义航点结构体，用于序列化响应
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Waypoint {
    pub seq: u16,
    pub lat: f64,
    pub lon: f64,
    pub alt: f32,
}
// 写入的结构体
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WaypointWrite {
    pub seq: u16,
}
#[derive(Debug)]
pub enum MavlinkActorMessage {
    // MAVLink 消息。Box 装箱以缩小枚举尺寸（MavMessage 含数百变体、体积大），
    // 让通道每个槽位更省内存（嵌入式友好）。
    MavlinkMessage(Box<(MavHeader, MavMessage)>),
    FenceCommand(serde_json::Value),
    RequestWaypointList, // 请求航点列表
    ArmDisarm { arm: bool },
    SetMode { mode: String },                     // 设置飞行模式
    SetWaypointList { waypoints: Vec<Waypoint> }, // 设置航点列表
    ClearWaypointList,                            // 清除航点列表
    /// 指点航行：飞控切到 GUIDED 后朝该点开（对应 C 版 simple_goto）。
    Goto { lat: f64, lon: f64, alt: f32 },
}
#[derive(Debug, Serialize, Deserialize, Clone)]

#[derive(Default)]
pub enum MissionState {
    #[default]
    Idle,
    Clearing,
    WaitingCount,
    Downloading {
        expected_count: u16,
        next_seq: u16,
        received: Vec<Waypoint>,
    },
    Uploading {
        waypoints: Vec<Waypoint>,
        current_index: usize,
    },
}
/// Actor 对外发出的任务事件；MQTT 发布侧只消费事件，不再维护第二份任务状态。
#[derive(Debug, Clone)]
pub enum MissionEvent {
    Fence(serde_json::Value),
    DownloadStart { total: u16 },
    Waypoint { total: u16, wp: Waypoint },
    DownloadComplete { waypoints: Vec<Waypoint> },
    UploadProgress { seq: u16 },
    UploadComplete,
    ClearComplete,
    // 导航（航点跟随由飞控 AUTO 模式执行，这里只跟踪进度并上报）
    /// 当前正在跟随的航点（MISSION_CURRENT）。seq 为飞控任务序号：0=HOME，1..N=航点。
    CurrentWp { seq: u16 },
    /// 到达某航点（MISSION_ITEM_REACHED）。
    ArrivedAtWp { seq: u16 },
    /// 整条航线跑完（到达最后一个航点）。
    WpCompleted,
}

// 定义 MavlinkActor
pub struct MavlinkActor {
    vehicle: Arc<Box<dyn MavConnection<MavMessage> + Send + Sync>>,
    fence: crate::fence::FenceTransfer,
    state: MissionState,
    pending_download: bool,
    goto_pending: bool,
    events: mpsc::Sender<MissionEvent>,
    /// 当前活动航线的真实航点数（不含 HOME）。用于判定是否跑完最后一点。
    /// 来源：上传时的 waypoints.len()，或下载时 MISSION_COUNT-1。
    active_mission_len: usize,
}

impl MavlinkActor {
    pub fn new(
        vehicle: Arc<Box<dyn MavConnection<MavMessage> + Send + Sync>>,
        events: mpsc::Sender<MissionEvent>,
    ) -> Self {
        Self {
            vehicle,
            fence: Default::default(),
            state: MissionState::Idle,
            pending_download: false,
            goto_pending: false,
            events,
            active_mission_len: 0,
        }
    }

    /// 发布任务事件；队列满时丢弃并告警（发布侧只是转发，丢了不影响协议状态机）。
    fn emit(&self, event: MissionEvent) {
        if self.events.try_send(event.clone()).is_err() {
            log::warn!("任务事件队列已满，丢弃事件: {event:?}");
        }
    }

    pub async fn run(mut self, mut rx: mpsc::Receiver<MavlinkActorMessage>) -> Result<()> {
        let mut fence_tick = tokio::time::interval(std::time::Duration::from_secs(1));
        loop {
            tokio::select! {
                _ = fence_tick.tick() => {
                    if let Some(v) = self.fence.tick() { self.emit(MissionEvent::Fence(v)); }
                }
                // 处理 Actor 消息
                Some(msg) = rx.recv() => {
                    match msg {
                        MavlinkActorMessage::FenceCommand(v) => {
                            if self.fence.busy() || !matches!(self.state, MissionState::Idle) {
                                self.emit(MissionEvent::Fence(serde_json::json!({"resource":"fence","type":"upload_error","error":"任务操作进行中，请等待完成"})));
                            } else if let Err(e) = self.fence.command(self.vehicle.as_ref().as_ref(), v) {
                                let v = self.fence.fail(e); self.emit(MissionEvent::Fence(v));
                            }
                        }
                     MavlinkActorMessage::MavlinkMessage(mav) => {
                            let (header, msg) = *mav;
                            // 处理 MAVLink 消息
                            self.handle_mavlink_message(header, msg)?;
                        }
                        MavlinkActorMessage::RequestWaypointList => {
                            // 处理航点列表请求
                            self.handle_request_waypoint_list()?;
                        }
                        MavlinkActorMessage::ArmDisarm { arm } => {
                            self.handle_arm_disarm(arm)?;
                        }
                        MavlinkActorMessage::SetMode { mode } => {
                            self.handle_set_mode(mode)?;
                        }
                        MavlinkActorMessage::SetWaypointList { waypoints } => {
                            self.handle_set_waypoint_list(waypoints)?;
                        }
                        MavlinkActorMessage::ClearWaypointList => {
                            self.handle_clear_waypoint_list()?;
                        }
                        MavlinkActorMessage::Goto { lat, lon, alt } => {
                            self.handle_goto(lat, lon, alt)?;
                        }
                    }
                }
                else => break,
            }
        }
        Ok(())
    }

    fn handle_mavlink_message(&mut self, _header: MavHeader, msg: MavMessage) -> Result<()> {
        if crate::fence::FenceTransfer::is_fence(&msg) || matches!(msg, MavMessage::SYS_STATUS(_) | MavMessage::COMMAND_ACK(_) | MavMessage::PARAM_VALUE(_) | MavMessage::HOME_POSITION(_) | MavMessage::FENCE_STATUS(_)) {
            match self.fence.handle(self.vehicle.as_ref().as_ref(), _header, &msg) {
                Ok(Some(v)) => self.emit(MissionEvent::Fence(v)),
                Err(e) => { let v=self.fence.fail(e); self.emit(MissionEvent::Fence(v)); }
                _ => {}
            }
            if crate::fence::FenceTransfer::is_fence(&msg) { return Ok(()); }
        }
        // 根据消息类型处理状态转换
        match msg {
            MavMessage::MISSION_COUNT(cnt) => {
                log::info!("航点数量:{cnt:?}");
                // MAVLink 约定：任务列表的 seq=0 是 HOME 位置，不是真实航点。
                // 真实航点是 seq=1..count-1，所以对外报告的真实数量 = count - 1。
                // 这与 C 版一致（C 版同样跳过 seq=0 并重映射为 0 基）。
                let real_total = cnt.count.saturating_sub(1);
                // 记录活动航线长度，供到达判定用（下载读回的航线同样要能识别跑完）。
                self.active_mission_len = real_total as usize;
                self.state = match self.state {
                    MissionState::WaitingCount => {
                        if real_total == 0 {
                            // 任务为空（只有 HOME 或全空）：仍发出 start + complete，给前端一个终止事件，
                            // 否则前端无法区分「空任务」与「命令失败/无响应」。
                            self.emit(MissionEvent::DownloadStart { total: 0 });
                            self.emit(MissionEvent::DownloadComplete { waypoints: Vec::new() });
                            MissionState::Idle
                        } else {
                            self.emit(MissionEvent::DownloadStart { total: real_total });
                            // 请求第一个航点（seq=0，即 HOME，协议上必须先取）
                            let req = MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
                                target_system: DEFAULT_TARGET_SYSTEM_ID,
                                target_component: DEFAULT_TARGET_COMPONENT_ID,
                                seq: 0,
                        ..Default::default()
                            });
                            if let Err(e) = self.vehicle.send_default(&req) {
                                log::error!("发送 MISSION_REQUEST_INT 失败: {}", e);
                                MissionState::Idle
                            } else {
                                MissionState::Downloading {
                                    expected_count: cnt.count,
                                    next_seq: 0,
                                    received: Vec::new(),
                                }
                            }
                        }
                    }
                    _ => self.state.clone(),
                };
            }
            MavMessage::MISSION_ITEM_INT(item) => {
                log::info!("航点信息:{item:?}");
                self.state = match std::mem::take(&mut self.state) {
                    MissionState::Downloading {
                        expected_count,
                        next_seq,
                        mut received,
                    } if item.seq == next_seq && item.seq < expected_count => {
                        // seq=0 是 HOME 位置，不是真实航点：跳过不存，但继续走协议请求下一个。
                        // 真实航点 seq>=1，重映射为 0 基（FC seq1 → 用户第 0 个航点）。
                        if item.seq == 0 {
                            log::debug!("收到 HOME 项(seq=0)，跳过不作为航点");
                        } else {
                            let wp = Waypoint {
                                seq: item.seq - 1,
                                lat: item.x as f64 / 1e7,
                                lon: item.y as f64 / 1e7,
                                alt: item.z,
                            };
                            received.push(wp.clone());
                            self.emit(MissionEvent::Waypoint {
                                total: expected_count - 1,
                                wp,
                            });
                        }

                        let following_seq = next_seq.saturating_add(1);
                        if following_seq < expected_count {
                            // 请求下一个航点
                            let req = MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
                                target_system: DEFAULT_TARGET_SYSTEM_ID,
                                target_component: DEFAULT_TARGET_COMPONENT_ID,
                                seq: following_seq,
                        ..Default::default()
                            });
                            if let Err(e) = self.vehicle.send_default(&req) {
                                log::error!("发送下一个 MISSION_REQUEST_INT 失败: {}", e);
                                MissionState::Idle
                            } else {
                                MissionState::Downloading {
                                    expected_count,
                                    next_seq: following_seq,
                                    received,
                                }
                            }
                        } else {
                            // 所有航点接收完毕
                            self.emit(MissionEvent::DownloadComplete {
                                waypoints: received.clone(),
                            });
                            MissionState::Idle
                        }
                    }
                    MissionState::Downloading {
                        expected_count,
                        next_seq,
                        received,
                    } => {
                        log::warn!(
                            "收到非预期航点，seq={}，期望={}，总数={}",
                            item.seq,
                            next_seq,
                            expected_count
                        );
                        MissionState::Downloading {
                            expected_count,
                            next_seq,
                            received,
                        }
                    }
                    _ => self.state.clone(),
                }
            }
            // HEARTBEAT
            MavMessage::HEARTBEAT(heartbeat) => {
                // 1Hz 心跳全量 dump 属于高频噪音，默认 DEBUG；需要排查时用 RUST_LOG=debug 打开。
                log::debug!("收到心跳: {heartbeat:?}");
            }
            // 导航进度：飞控 AUTO 模式跟随航线时，用这两条消息跟踪当前航点与到达。
            MavMessage::MISSION_CURRENT(cur) => {
                self.emit(MissionEvent::CurrentWp { seq: cur.seq });
            }
            MavMessage::MISSION_ITEM_REACHED(rid) => {
                log::info!("飞控到达航点 seq={}", rid.seq);
                self.emit(MissionEvent::ArrivedAtWp { seq: rid.seq });
                // 最后一个航点（FC 序号 = 真实航点数，因 seq0 是 HOME）即整条航线跑完。
                if self.active_mission_len > 0 && rid.seq as usize == self.active_mission_len {
                    self.emit(MissionEvent::WpCompleted);
                }
            }
            // 新版飞控通常使用 MISSION_REQUEST_INT；保留旧消息以兼容老设备。
            MavMessage::MISSION_REQUEST_INT(req) => {
                log::info!("收到 MISSION_REQUEST_INT 航点请求: {req:?}");
                self.handle_mission_request(req.seq)?;
            }
            #[allow(deprecated)]
            MavMessage::MISSION_REQUEST(req) => {
                log::info!("收到旧版 MISSION_REQUEST 航点请求: {req:?}");
                self.handle_mission_request(req.seq)?;
            }
            // 加解锁
            MavMessage::COMMAND_ACK(ack) => {
                if _header.system_id != u32::from(DEFAULT_TARGET_SYSTEM_ID) || _header.component_id>1 {return Ok(());}
                use mavlink::dialects::ardupilotmega::MavResult;
                let operation=match ack.command {MAV_CMD_COMPONENT_ARM_DISARM=>Some("arm"),MAV_CMD_DO_SET_MODE=>Some("set_mode"),_=>None};
                if ack.result!=MavResult::MAV_RESULT_IN_PROGRESS {
                    if let Some(operation)=operation {
                        self.emit(MissionEvent::Fence(serde_json::json!({"resource":"control","type":"operation_result","operation":operation,"success":ack.result==MavResult::MAV_RESULT_ACCEPTED,"error":format!("飞控返回 {:?}",ack.result)})));
                    }
                }
            }
            MavMessage::MISSION_ACK(ack) if self.goto_pending && matches!(self.state,MissionState::Idle) => {
                self.goto_pending=false;
                self.emit(MissionEvent::Fence(serde_json::json!({"resource":"control","type":"operation_result","operation":"goto","success":ack.mavtype==mavlink::dialects::ardupilotmega::MavMissionResult::MAV_MISSION_ACCEPTED,"error":format!("飞控返回 {:?}",ack.mavtype)})));
            }
            MavMessage::MISSION_ACK(ack) if ack.mavtype != mavlink::dialects::ardupilotmega::MavMissionResult::MAV_MISSION_ACCEPTED => {
                self.state=MissionState::Idle;
                self.pending_download=false;
                self.emit(MissionEvent::Fence(serde_json::json!({"resource":"mission","type":"upload_error","error":format!("飞控拒绝任务操作: {:?}",ack.mavtype)})));
            }
            MavMessage::MISSION_ACK(_ack) => match &self.state {
                MissionState::Clearing => {
                    self.state = MissionState::Idle;
                    log::info!("清除航线完成");
                    self.emit(MissionEvent::ClearComplete);
                }
                MissionState::Uploading {
                    waypoints,
                    current_index,
                } if *current_index == waypoints.len() => {
                    if self.pending_download {
                        self.pending_download = false;
                        self.send_mission_request_list()?;
                    } else {
                        self.state = MissionState::Idle;
                        self.emit(MissionEvent::UploadComplete);
                    }
                }
                MissionState::Uploading { .. } => {
                    log::debug!("忽略航点上传完成前收到的 MISSION_ACK");
                }
                _ => {}
            },
            _ => {}
        }

        Ok(())
    }

    fn handle_mission_request(&mut self, seq: u16) -> Result<()> {
        self.state = match std::mem::take(&mut self.state) {
            MissionState::Uploading { waypoints, .. } => {
                if seq == 0 {
                    // seq=0 是 HOME 位置：发 DO_SET_HOME 项占位（与 C 版一致），
                    // 这样真实航点才能从 seq=1 开始，避免 0,0 伪航点。
                    let item = MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA {
                        target_system: DEFAULT_TARGET_SYSTEM_ID,
                        target_component: DEFAULT_TARGET_COMPONENT_ID,
                        seq: 0,
                        frame: mavlink::dialects::ardupilotmega::MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
                        command: mavlink::dialects::ardupilotmega::MavCmd::MAV_CMD_DO_SET_HOME,
                        current: 1,
                        autocontinue: 1,
                        param1: 1.0,
                        param2: 0.0,
                        param3: 0.0,
                        param4: 0.0,
                        x: 0,
                        y: 0,
                        z: 0.0,
                        ..Default::default()
                    });
                    if let Err(e) = self.vehicle.send_default(&item) {
                        log::error!("发送 HOME 项失败: {}", e);
                        MissionState::Idle
                    } else {
                        // HOME 不计入上传进度（前端 total 是真实航点数）。
                        MissionState::Uploading {
                            waypoints,
                            current_index: 0,
                        }
                    }
                } else if (seq as usize) <= waypoints.len() {
                    // 真实航点从 seq=1 开始：FC seq1 → waypoints[0]
                    let wp = &waypoints[seq as usize - 1];
                    let item = MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA {
                        target_system: DEFAULT_TARGET_SYSTEM_ID,
                        target_component: DEFAULT_TARGET_COMPONENT_ID,
                        seq,
                        frame: mavlink::dialects::ardupilotmega::MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
                        command: mavlink::dialects::ardupilotmega::MavCmd::MAV_CMD_NAV_WAYPOINT,
                        current: 0,
                        autocontinue: 1,
                        param1: 0.0,
                        param2: 0.0,
                        param3: 0.0,
                        param4: 0.0,
                        x: (wp.lat * 1e7) as i32,
                        y: (wp.lon * 1e7) as i32,
                        z: wp.alt,
                        ..Default::default()
                    });
                    if let Err(e) = self.vehicle.send_default(&item) {
                        log::error!("发送航点失败: {}", e);
                        MissionState::Idle
                    } else {
                        // 用 0 基真实航点序号上报进度，让前端计数与 total 对齐。
                        self.emit(MissionEvent::UploadProgress { seq: seq - 1 });
                        MissionState::Uploading {
                            waypoints,
                            current_index: seq as usize,
                        }
                    }
                } else {
                    log::warn!("收到超出范围的航点请求，seq={seq}");
                    MissionState::Idle
                }
            }
            other => other,
        };
        Ok(())
    }

    fn handle_set_waypoint_list(&mut self, waypoints: Vec<Waypoint>) -> Result<()> {
        if self.fence.busy() { log::warn!("围栏操作进行中，暂不处理航线操作"); return Ok(()); }
        log::info!("收到设置航点列表请求，共 {} 个航点", waypoints.len());
        if !matches!(self.state, MissionState::Idle) {
            log::warn!("任务操作正在进行，拒绝并发写入航线请求");
            return Ok(());
        }
        if waypoints.len() > u16::MAX as usize {
            log::error!("航点数量超过 MAVLink 限制: {}", waypoints.len());
            return Ok(());
        }
        self.pending_download = false;
        if waypoints.is_empty() {
            return self.handle_clear_waypoint_list();
        }

        // MISSION_COUNT 会替换飞控上的任务列表，无需先清除旧航线。
        // 这样也不会把清除操作的 ACK 误判成上传完成。
        self.state = MissionState::Uploading {
            waypoints: waypoints.clone(),
            current_index: 0,
        };
        self.active_mission_len = waypoints.len();
        self.send_mission_count(&waypoints)
    }

    fn handle_clear_waypoint_list(&mut self) -> Result<()> {
        if self.fence.busy() { log::warn!("围栏操作进行中，暂不处理航线操作"); return Ok(()); }
        if !matches!(self.state, MissionState::Idle) {
            log::warn!("任务操作正在进行，拒绝清除航线请求");
            return Ok(());
        }

        self.pending_download = false;
        let clear_msg = MavMessage::MISSION_CLEAR_ALL(MISSION_CLEAR_ALL_DATA {
            target_system: DEFAULT_TARGET_SYSTEM_ID,
            target_component: DEFAULT_TARGET_COMPONENT_ID,
                        ..Default::default()
        });
        if let Err(e) = self.vehicle.send_default(&clear_msg) {
            log::error!("发送清除航点命令失败: {}", e);
        } else {
            self.state = MissionState::Clearing;
        }
        Ok(())
    }

    /// 指点航行：飞控需处于 GUIDED 模式，发 MISSION_ITEM_INT(current=2) 让它朝目标点开。
    /// 对应 C 版 `VcsMav::simple_goto`。
    fn handle_goto(&mut self, lat: f64, lon: f64, alt: f32) -> Result<()> {
        if self.fence.busy() || !matches!(self.state,MissionState::Idle) {
            self.emit(MissionEvent::Fence(serde_json::json!({"resource":"control","type":"operation_error","operation":"goto","error":"任务传输进行中，请稍后重试"})));return Ok(());
        }
        log::info!("收到指点航行: lat={lat} lon={lon} alt={alt}");
        let item = MavMessage::MISSION_ITEM_INT(MISSION_ITEM_INT_DATA {
            target_system: DEFAULT_TARGET_SYSTEM_ID,
            target_component: DEFAULT_TARGET_COMPONENT_ID,
            seq: 0,
            frame: mavlink::dialects::ardupilotmega::MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
            command: mavlink::dialects::ardupilotmega::MavCmd::MAV_CMD_NAV_WAYPOINT,
            current: 2, // 2 = guided mode change only（MAVLink 约定）
            autocontinue: 0,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: (lat * 1e7) as i32,
            y: (lon * 1e7) as i32,
            z: alt,
                        ..Default::default()
        });
        if let Err(e) = self.vehicle.send_default(&item) {
            log::error!("发送指点航行失败: {}", e);
            self.emit(MissionEvent::Fence(serde_json::json!({"resource":"control","type":"operation_error","operation":"goto","error":e.to_string()})));
        } else {
            self.goto_pending=true;
        }
        Ok(())
    }

    fn send_mission_count(&mut self, waypoints: &[Waypoint]) -> Result<()> {
        // seq=0 是 HOME 位置，真实航点占 seq=1..N，所以总数要 +1（与 C 版一致）。
        let count_msg = MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
            target_system: DEFAULT_TARGET_SYSTEM_ID,
            target_component: DEFAULT_TARGET_COMPONENT_ID,
            count: (waypoints.len() + 1) as u16,
                        ..Default::default()
        });
        if let Err(e) = self.vehicle.send_default(&count_msg) {
            log::error!("发送航点数量失败: {}", e);
            self.state = MissionState::Idle;
        }
        Ok(())
    }

    fn handle_request_waypoint_list(&mut self) -> Result<()> {
        if self.fence.busy() { log::warn!("围栏操作进行中，暂不处理航线操作"); return Ok(()); }
        log::info!("收到航点列表请求命令");
        match self.state {
            MissionState::Idle => self.send_mission_request_list(),
            MissionState::Uploading { .. } => {
                self.pending_download = true;
                log::warn!("当前正在写入航线，读取请求已排队等待上传完成");
                Ok(())
            }
            MissionState::Clearing
            | MissionState::WaitingCount
            | MissionState::Downloading { .. } => {
                log::warn!("当前正在读取航线，忽略重复读取请求");
                Ok(())
            }
        }
    }

    fn send_mission_request_list(&mut self) -> Result<()> {
        let req = MavMessage::MISSION_REQUEST_LIST(MISSION_REQUEST_LIST_DATA {
            target_system: DEFAULT_TARGET_SYSTEM_ID,
            target_component: DEFAULT_TARGET_COMPONENT_ID,
                        ..Default::default()
        });
        if let Err(e) = self.vehicle.send_default(&req) {
            log::error!("发送 MISSION_REQUEST_LIST 失败: {}", e);
            self.state = MissionState::Idle;
        } else {
            self.state = MissionState::WaitingCount;
        }
        Ok(())
    }

    fn handle_arm_disarm(&mut self, arm: bool) -> Result<()> {
        log::info!("收到解锁/上锁命令: {}", arm);
        let msg = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
            target_system: DEFAULT_TARGET_SYSTEM_ID,
            target_component: DEFAULT_TARGET_COMPONENT_ID,
            command: MAV_CMD_COMPONENT_ARM_DISARM, // 400
            confirmation: 1,                       // 0=首次发送，1=确认
            param1: if arm { 1.0 } else { 0.0 },
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            param5: 0.0,
            param6: 0.0,
            param7: 0.0,
        });
        if let Err(e) = self.vehicle.send_default(&msg) {
            log::error!("发送解锁/上锁命令失败: {}", e);
            self.emit(MissionEvent::Fence(serde_json::json!({"resource":"control","type":"operation_error","operation":"arm","error":e.to_string()})));
        }
        Ok(())
    }
    fn handle_set_mode(&mut self, mode: String) -> Result<()> {
        log::info!("收到模式切换命令: {}", mode);
        let mode_value = match mode.as_str() {
            "MANUAL" => RoverMode::ROVER_MODE_MANUAL as u16,
            "ACRO" => RoverMode::ROVER_MODE_ACRO as u16,
            "STEERING" => RoverMode::ROVER_MODE_STEERING as u16,
            "HOLD" => RoverMode::ROVER_MODE_HOLD as u16,
            "LOITER" => RoverMode::ROVER_MODE_LOITER as u16,
            "FOLLOW" => RoverMode::ROVER_MODE_FOLLOW as u16,
            "SIMPLE" => RoverMode::ROVER_MODE_SIMPLE as u16,
            "DOCK" => RoverMode::ROVER_MODE_DOCK as u16,
            "CIRCLE" => RoverMode::ROVER_MODE_CIRCLE as u16,
            "AUTO" => RoverMode::ROVER_MODE_AUTO as u16,
            "RTL" => RoverMode::ROVER_MODE_RTL as u16,
            "SMART_RTL" => RoverMode::ROVER_MODE_SMART_RTL as u16,
            "GUIDED" => RoverMode::ROVER_MODE_GUIDED as u16,
            "INITIALISING" => RoverMode::ROVER_MODE_INITIALIZING as u16,
            _ => {
                log::warn!("未知的飞行模式: {}", mode);
                self.emit(MissionEvent::Fence(serde_json::json!({"resource":"control","type":"operation_error","operation":"set_mode","error":format!("Rover 不支持模式 {mode}")})));
                return Ok(());
            }
        };

        let msg = MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
            target_system: DEFAULT_TARGET_SYSTEM_ID,
            target_component: DEFAULT_TARGET_COMPONENT_ID,
            command: MAV_CMD_DO_SET_MODE, // MAV_CMD_DO_SET_MODE 的命令编号
            confirmation: 0,
            param1: 1.0,               // 固定为1.0
            param2: mode_value as f32, // 传入的模式编号
            param3: 0.0,
            param4: 0.0,
            param5: 0.0,
            param6: 0.0,
            param7: 0.0,
        });
        if let Err(e) = self.vehicle.send_default(&msg) {
            log::error!("发送模式切换命令失败: {}", e);
            self.emit(MissionEvent::Fence(serde_json::json!({"resource":"control","type":"operation_error","operation":"set_mode","error":e.to_string()})));
        };
        Ok(())
    }
}

pub fn heartbeat_message() -> mavlink::dialects::ardupilotmega::MavMessage {
    mavlink::dialects::ardupilotmega::MavMessage::HEARTBEAT(mavlink::dialects::ardupilotmega::HEARTBEAT_DATA {
        custom_mode: 0,
        mavtype: mavlink::dialects::ardupilotmega::MavType::MAV_TYPE_QUADROTOR,
        autopilot: mavlink::dialects::ardupilotmega::MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
        base_mode: mavlink::dialects::ardupilotmega::MavModeFlag::empty(),
        system_status: mavlink::dialects::ardupilotmega::MavState::MAV_STATE_STANDBY,
        mavlink_version: 0x3,
    })
}

pub fn request_parameters() -> mavlink::dialects::ardupilotmega::MavMessage {
    mavlink::dialects::ardupilotmega::MavMessage::PARAM_REQUEST_LIST(
        mavlink::dialects::ardupilotmega::PARAM_REQUEST_LIST_DATA {
            target_system: DEFAULT_TARGET_SYSTEM_ID,
            target_component: DEFAULT_TARGET_COMPONENT_ID,
        },
    )
}

/// 用 MAV_CMD_SET_MESSAGE_INTERVAL 命令逐条订阅关键遥测。
/// ArduPilot 4.x 已不支持旧的 REQUEST_DATA_STREAM（message_id=0），所以得逐条发命令。
/// param1 = message_id，param2 = 期望间隔（毫秒）。返回一批 COMMAND_LONG 消息，由调用者逐条发送。
pub fn request_streams() -> Vec<mavlink::dialects::ardupilotmega::MavMessage> {
    // (message_id, 间隔微秒)
    // message_id 按 MAVLink 规范固定值。
    // 【重要】param2 单位是**微秒（µs）**，不是毫秒！
    //   1Hz  = 1000000 µs    5Hz  = 200000 µs
    //   2Hz  = 500000 µs     4Hz  = 250000 µs
    // 之前传毫秒（如 200）会被 ArduPilot 解释为 200µs ≈ 5kHz，飞控内部限到最高频，
    // 导致前端 UI 闪烁。前端 30-60Hz 刷新时，遥测 2-5Hz 就足够平滑。
    let streams: &[(u32, f32)] = &[
        (30,  200_000.0),  // ATTITUDE                 5 Hz
        (33,  250_000.0),  // GLOBAL_POSITION_INT      4 Hz
        (24,  500_000.0),  // GPS_RAW_INT              2 Hz
        (1,   500_000.0),  // SYS_STATUS               2 Hz
        (147, 1_000_000.0),// BATTERY_STATUS           1 Hz
        (162, 1_000_000.0),// FENCE_STATUS             1 Hz
        (29,  500_000.0),  // SCALED_PRESSURE          2 Hz
        (100, 500_000.0),  // SCALED_IMU               2 Hz
        (37,  200_000.0),  // SERVO_OUTPUT_RAW         5 Hz
    ];

    streams.iter().map(|&(msg_id, interval)| {
        mavlink::dialects::ardupilotmega::MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
            target_system: DEFAULT_TARGET_SYSTEM_ID,
            target_component: DEFAULT_TARGET_COMPONENT_ID,
            command: MAV_CMD_SET_MESSAGE_INTERVAL,
            confirmation: 0,
            param1: msg_id as f32,
            param2: interval,
            param3: 0.0,
            param4: 0.0,
            param5: 0.0,
            param6: 0.0,
            param7: 0.0,
        })
    }).collect()
}
