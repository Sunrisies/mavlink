//! 围栏任务传输，复用 MQTT 任务通道，独立于航线状态。
use mavlink::{MavConnection, MavHeader, dialects::ardupilotmega::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const FENCE: MavMissionType = MavMissionType::MAV_MISSION_TYPE_FENCE;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Vertex { pub lat: f64, pub lon: f64 }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Polygon { pub shape: String, pub rule: String, pub vertices: Vec<Vertex> }
enum Transfer {
    Idle,
    Upload { items:Vec<MISSION_ITEM_INT_DATA>, sent:Vec<bool> },
    Count,
    Download { count: u16, items: Vec<MISSION_ITEM_INT_DATA> },
    Clear,
    Enable {enabled:bool,acknowledged:bool},
    Status,
    Action { expected: Option<u8> },
    HomeAck { lat:f64, lon:f64, alt:f32 },
    Home { expected: Option<(f64,f64,f32)> },
}
pub struct FenceTransfer { state: Transfer, deadline: Instant, retry_message:Option<MavMessage>,retry_at:Instant,retries:u8 }
impl Default for FenceTransfer {
    fn default() -> Self { Self { state: Transfer::Idle, deadline: Instant::now(),retry_message:None,retry_at:Instant::now(),retries:0 } }
}
impl FenceTransfer {
    pub fn retry_tick(&mut self,conn:&dyn MavConnection<MavMessage>)->Option<Value> {
        if !self.busy(){self.retry_message=None;return None;}
        if self.retry_at.elapsed()<Duration::from_millis(1500){return None;}
        let msg=self.retry_message.clone()?;
        if self.retries>=3{return Some(self.fail("围栏请求重试耗尽，可重新操作"));}
        self.retries+=1;self.retry_at=Instant::now();
        if let Err(e)=conn.send_default(&msg){return Some(self.fail(e));}
        None
    }
    fn request_item(&mut self,conn:&dyn MavConnection<MavMessage>,seq:u16)->anyhow::Result<()> {
        let msg=MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID,target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID,seq,mission_type:FENCE});
        conn.send_default(&msg)?;self.retry_message=Some(msg);self.retry_at=Instant::now();self.retries=0;Ok(())
    }
    pub fn busy(&self) -> bool { !matches!(self.state, Transfer::Idle) }
    fn event(kind: &str, extra: Value) -> Value {
        let mut v = json!({"resource":"fence", "type":kind});
        if let Some(o) = extra.as_object() { v.as_object_mut().unwrap().extend(o.clone()); }
        v
    }
    pub fn tick(&mut self) -> Option<Value> {
        if self.busy() && Instant::now() > self.deadline {
            self.state = Transfer::Idle;
            return Some(Self::event("upload_error", json!({"error":"围栏操作超时，请重试"})));
        }
        None
    }
    pub fn command(&mut self, conn: &dyn MavConnection<MavMessage>, v: Value) -> anyhow::Result<Option<Value>> {
        anyhow::ensure!(!self.busy(), "围栏操作进行中");
        let msg = match v["type"].as_str().unwrap_or("") {
            "get_status" => {
                self.state=Transfer::Status;
                MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID,target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID,command:MavCmd::MAV_CMD_REQUEST_MESSAGE,param1:162.0,..Default::default()})
            }
            "get_action" => {
                self.state=Transfer::Action {expected:None};
                action_request()
            }
            "set_action" => {
                let action=v["action"].as_u64().filter(|a|*a<=4).ok_or_else(||anyhow::anyhow!("Rover 越界动作必须为 0 到 4"))? as u8;
                self.state=Transfer::Action {expected:Some(action)};
                MavMessage::PARAM_SET(PARAM_SET_DATA {target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID,target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID,param_id:mavlink::types::CharArray::from("FENCE_ACTION"),param_value:action as f32,param_type:MavParamType::MAV_PARAM_TYPE_INT8})
            }
            "get_home" => { self.state=Transfer::Home {expected:None}; home_request() }
            "set_home" => {
                let lat=v["lat"].as_f64().ok_or_else(||anyhow::anyhow!("缺少纬度"))?;
                let lon=v["lon"].as_f64().ok_or_else(||anyhow::anyhow!("缺少经度"))?;
                let alt=v["alt"].as_f64().ok_or_else(||anyhow::anyhow!("缺少海拔高度"))?;
                anyhow::ensure!(lat.is_finite() && lon.is_finite() && alt.is_finite() && lat.abs()<=90.0 && lon.abs()<=180.0 && alt.abs()<100000.0,"Home 坐标或海拔非法");
                self.state=Transfer::HomeAck {lat,lon,alt:alt as f32};
                MavMessage::COMMAND_INT(COMMAND_INT_DATA {target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID,target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID,command:MavCmd::MAV_CMD_DO_SET_HOME,frame:MavFrame::MAV_FRAME_GLOBAL,x:(lat*1e7).round() as i32,y:(lon*1e7).round() as i32,z:alt as f32,..Default::default()})
            }
            "set_list" => {
                let polygons: Vec<Polygon> = serde_json::from_value(v["data"].clone())?;
                let items = encode(&polygons)?;
                anyhow::ensure!(!items.is_empty(), "清空围栏请使用 clear_list");
                let count = items.len() as u16;
                self.state = Transfer::Upload {sent:vec![false;items.len()],items};
                MavMessage::MISSION_COUNT(MISSION_COUNT_DATA { target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID, target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID, count, mission_type:FENCE, ..Default::default() })
            }
            "get_list" => {
                self.state = Transfer::Count;
                MavMessage::MISSION_REQUEST_LIST(MISSION_REQUEST_LIST_DATA { target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID, target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID, mission_type:FENCE })
            }
            "clear_list" => {
                self.state = Transfer::Clear;
                MavMessage::MISSION_CLEAR_ALL(MISSION_CLEAR_ALL_DATA { target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID, target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID, mission_type:FENCE })
            }
            "enable_fence" => {
                let enabled = v["enabled"].as_bool().ok_or_else(|| anyhow::anyhow!("缺少 enabled"))?;
                self.state = Transfer::Enable {enabled,acknowledged:false};
                MavMessage::COMMAND_LONG(COMMAND_LONG_DATA { target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID, target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID, command:MavCmd::MAV_CMD_DO_FENCE_ENABLE, param1:if enabled {1.0} else {0.0}, param2:if enabled {4.0} else {0.0}, ..Default::default() })
            }
            _ => anyhow::bail!("未知围栏命令"),
        };
        self.deadline = Instant::now() + Duration::from_secs(10);
        if let Err(e) = conn.send_default(&msg) { self.state = Transfer::Idle; return Err(e.into()); }
        self.retry_message=if matches!(msg,MavMessage::MISSION_COUNT(_)|MavMessage::MISSION_REQUEST_LIST(_)){Some(msg)}else{None};self.retry_at=Instant::now();self.retries=0;
        if matches!(self.state,Transfer::Action{expected:Some(_)}) {
            conn.send_default(&action_request())?;
        }
        Ok(None)
    }
    pub fn is_fence(msg: &MavMessage) -> bool {
        #[allow(deprecated)]
        match msg {
            MavMessage::MISSION_COUNT(v) => v.mission_type == FENCE,
            MavMessage::MISSION_ITEM_INT(v) => v.mission_type == FENCE,
            MavMessage::MISSION_REQUEST(v) => v.mission_type == FENCE,
            MavMessage::MISSION_REQUEST_INT(v) => v.mission_type == FENCE,
            MavMessage::MISSION_ACK(v) => v.mission_type == FENCE,
            _ => false,
        }
    }
    pub fn handle(&mut self, conn: &dyn MavConnection<MavMessage>, h: MavHeader, msg: &MavMessage) -> anyhow::Result<Option<Value>> {
        if h.system_id != u32::from(crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID) || h.component_id > 1 { return Ok(None); }
        if let MavMessage::SYS_STATUS(v)=msg {
            let mask=1u32<<20;
            if let Transfer::Enable {enabled,acknowledged:true}=self.state {
                let actual=v.onboard_control_sensors_enabled.bits() & mask != 0;
                if actual==enabled {
                    self.state=Transfer::Idle;
                    return Ok(Some(Self::event("enable_complete",json!({"enabled":actual}))));
                }
            }
            return Ok(None);
        }
        if let MavMessage::FENCE_STATUS(v)=msg {
            let confirmed=matches!(self.state,Transfer::Status);
            if confirmed {self.state=Transfer::Idle;}
            return Ok(Some(Self::event("fence_status",json!({"confirmed":confirmed,"breached":v.breach_status!=0,"breach_count":v.breach_count,"breach_type":format!("{:?}",v.breach_type),"breach_time_ms":v.breach_time}))));
        }
        if let MavMessage::PARAM_VALUE(v)=msg {
            if String::from_utf8_lossy(&*v.param_id).trim_end_matches('\0')=="FENCE_ACTION" {
                if let Transfer::Action {expected}=self.state {
                    self.state=Transfer::Idle;
                    if let Some(expected)=expected {anyhow::ensure!((v.param_value-expected as f32).abs()<0.01,"越界动作回读不一致: {}",v.param_value);}
                    return Ok(Some(Self::event("action_complete",json!({"action":v.param_value}))));
                }
            }
        }
        if let MavMessage::HOME_POSITION(v)=msg {
            let lat=v.latitude as f64/1e7; let lon=v.longitude as f64/1e7; let alt=v.altitude as f32/1000.0;
            let confirmed=matches!(self.state,Transfer::Home{..});
            if let Transfer::Home {expected}=self.state {
                self.state=Transfer::Idle;
                if let Some((a,b,c))=expected {anyhow::ensure!((a-lat).abs()<2e-7 && (b-lon).abs()<2e-7 && (c-alt).abs()<0.1,"Home 回读与设置不一致");}
            }
            return Ok(Some(Self::event("home_position",json!({"lat":lat,"lon":lon,"alt":alt,"confirmed":confirmed}))));
        }
        if let MavMessage::COMMAND_ACK(a) = msg {
            if a.command==MavCmd::MAV_CMD_REQUEST_MESSAGE && matches!(self.state,Transfer::Home{..}|Transfer::Status) {
                anyhow::ensure!(matches!(a.result,MavResult::MAV_RESULT_ACCEPTED|MavResult::MAV_RESULT_IN_PROGRESS),"飞控拒绝读取请求: {:?}",a.result);
            }
            if a.command==MavCmd::MAV_CMD_DO_SET_HOME {
                if let Transfer::HomeAck {lat,lon,alt}=self.state {
                    if a.result==MavResult::MAV_RESULT_IN_PROGRESS {return Ok(None);}
                    anyhow::ensure!(a.result==MavResult::MAV_RESULT_ACCEPTED,"设置 Home 被拒绝: {:?}",a.result);
                    self.state=Transfer::Home {expected:Some((lat,lon,alt))};
                    conn.send_default(&home_request())?;
                    self.deadline=Instant::now()+Duration::from_secs(10);
                }
            }
            if a.command == MavCmd::MAV_CMD_DO_FENCE_ENABLE && matches!(self.state, Transfer::Enable{..}) {
                if a.result == MavResult::MAV_RESULT_IN_PROGRESS { return Ok(None); }
                anyhow::ensure!(a.result == MavResult::MAV_RESULT_ACCEPTED, "围栏启停被拒绝: {:?}", a.result);
                if let Transfer::Enable {enabled,..}=self.state {self.state=Transfer::Enable {enabled,acknowledged:true};}
                conn.send_default(&MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID,target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID,command:MavCmd::MAV_CMD_REQUEST_MESSAGE,param1:1.0,..Default::default()}))?;
                self.deadline=Instant::now()+Duration::from_secs(10);
                return Ok(None);
            }
            return Ok(None);
        }
        if !Self::is_fence(msg) || !self.busy() { return Ok(None); }
        self.deadline = Instant::now() + Duration::from_secs(10);
        #[allow(deprecated)]
        let seq = match msg { MavMessage::MISSION_REQUEST(v) => Some(v.seq), MavMessage::MISSION_REQUEST_INT(v) => Some(v.seq), _ => None };
        if let (Some(seq), Transfer::Upload {items,sent}) = (seq, &mut self.state) {
            self.retry_message=None;
            let item = items.get(seq as usize).ok_or_else(|| anyhow::anyhow!("围栏请求序号越界"))?;
            conn.send_default(&MavMessage::MISSION_ITEM_INT(item.clone()))?;
            sent[seq as usize]=true;
            return Ok(Some(Self::event("upload_progress", json!({"seq":seq,"total":items.len()}))));
        }
        match msg {
            MavMessage::MISSION_ACK(a) => {
                if a.mavtype == MavMissionResult::MAV_MISSION_ACCEPTED {
                    match &self.state {
                        Transfer::Upload {sent,..} if sent.iter().all(|s|*s) => {},
                        Transfer::Clear => {},
                        _ => return Ok(None),
                    }
                }
                let kind = if matches!(self.state, Transfer::Clear) {"clear_complete"} else {"upload_complete"};
                self.state = Transfer::Idle;
                anyhow::ensure!(a.mavtype == MavMissionResult::MAV_MISSION_ACCEPTED, "飞控拒绝围栏: {:?}", a.mavtype);
                return Ok(Some(Self::event(kind, json!({}))));
            }
            MavMessage::MISSION_COUNT(c) if matches!(self.state, Transfer::Count) => {
                anyhow::ensure!(c.count<=500,"当前工具最多读取 500 个围栏顶点");
                self.state = Transfer::Download { count:c.count, items:Vec::new() };
                if c.count > 0 { self.request_item(conn, 0)?; return Ok(None); }
            }
            MavMessage::MISSION_ITEM_INT(it) => {
                if let Transfer::Download { count, items } = &mut self.state {
                    if it.seq as usize != items.len() { return Ok(None); }
                    items.push(it.clone());
                    if items.len() < *count as usize { let next=items.len() as u16;self.request_item(conn, next)?; return Ok(None); }
                } else { return Ok(None); }
            }
            _ => return Ok(None),
        }
        if let Transfer::Download { items, .. } = std::mem::replace(&mut self.state, Transfer::Idle) {
            conn.send_default(&MavMessage::MISSION_ACK(MISSION_ACK_DATA { target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID,target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID,mission_type:FENCE,mavtype:MavMissionResult::MAV_MISSION_ACCEPTED,..Default::default() }))?;
            let polygons = decode(&items)?;
            return Ok(Some(Self::event("waypoints_complete", json!({"data":polygons,"count":polygons.len()}))));
        }
        Ok(None)
    }
    pub fn fail(&mut self, error: impl std::fmt::Display) -> Value {
        self.state = Transfer::Idle;
        self.retry_message=None;
        Self::event("upload_error", json!({"error":error.to_string()}))
    }
}
fn home_request()->MavMessage {
    MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID,target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID,command:MavCmd::MAV_CMD_REQUEST_MESSAGE,param1:242.0,..Default::default()})
}
fn action_request()->MavMessage {
    MavMessage::PARAM_REQUEST_READ(PARAM_REQUEST_READ_DATA {target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID,target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID,param_id:mavlink::types::CharArray::from("FENCE_ACTION"),param_index:-1})
}
fn encode(polygons: &[Polygon]) -> anyhow::Result<Vec<MISSION_ITEM_INT_DATA>> {
    anyhow::ensure!(polygons.len()<=32 && polygons.iter().map(|p|p.vertices.len()).sum::<usize>()<=500,"最多 32 个区域、合计 500 个围栏顶点");
    let mut items = Vec::new();
    for p in polygons {
        anyhow::ensure!(p.shape == "polygon" && (p.rule == "inclusion" || p.rule == "exclusion"), "仅支持允许/禁止多边形");
        anyhow::ensure!(p.vertices.len() >= 3, "多边形至少三个顶点");
        validate_polygon(&p.vertices)?;
        for (i,v) in p.vertices.iter().enumerate() {
            anyhow::ensure!(v.lat.is_finite() && v.lon.is_finite() && v.lat.abs()<=90.0 && v.lon.abs()<=180.0, "围栏坐标非法");
            anyhow::ensure!(!p.vertices[..i].iter().any(|q| q.lat == v.lat && q.lon == v.lon), "围栏顶点重复");
            items.push(MISSION_ITEM_INT_DATA { target_system:crate::mavlink_actor::DEFAULT_TARGET_SYSTEM_ID,target_component:crate::mavlink_actor::DEFAULT_TARGET_COMPONENT_ID,seq:items.len() as u16, frame:MavFrame::MAV_FRAME_GLOBAL, command:if p.rule=="inclusion" {MavCmd::MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION} else {MavCmd::MAV_CMD_NAV_FENCE_POLYGON_VERTEX_EXCLUSION}, param1:p.vertices.len() as f32,x:(v.lat*1e7).round() as i32,y:(v.lon*1e7).round() as i32,mission_type:FENCE,..Default::default() });
        }
    }
    anyhow::ensure!(items.len() <= u16::MAX as usize, "围栏顶点过多");
    Ok(items)
}
fn decode(items: &[MISSION_ITEM_INT_DATA]) -> anyhow::Result<Vec<Polygon>> {
    let mut result = Vec::new(); let mut i=0;
    while i<items.len() {
        let it=&items[i];
        let rule=match it.command { MavCmd::MAV_CMD_NAV_FENCE_POLYGON_VERTEX_INCLUSION=>"inclusion", MavCmd::MAV_CMD_NAV_FENCE_POLYGON_VERTEX_EXCLUSION=>"exclusion", _=>anyhow::bail!("飞控含当前界面不支持的围栏类型，请使用 Mission Planner 管理") };
        let n=it.param1 as usize;
        anyhow::ensure!(n>=3 && i+n<=items.len(), "围栏顶点数量非法");
        anyhow::ensure!(items[i..i+n].iter().all(|v| v.command==it.command && v.param1==it.param1), "围栏分组不一致");
        let vertices=items[i..i+n].iter().map(|v|Vertex {lat:v.x as f64/1e7,lon:v.y as f64/1e7}).collect();
        result.push(Polygon {shape:"polygon".into(),rule:rule.into(),vertices}); i+=n;
    }
    Ok(result)
}
fn validate_polygon(v:&[Vertex]) -> anyhow::Result<()> {
    fn cross(a:&Vertex,b:&Vertex,c:&Vertex)->f64 { (b.lon-a.lon)*(c.lat-a.lat)-(b.lat-a.lat)*(c.lon-a.lon) }
    let n=v.len();
    let area:f64=(0..n).map(|i| {let a=&v[i];let b=&v[(i+1)%n];a.lon*b.lat-b.lon*a.lat}).sum();
    anyhow::ensure!(area.is_finite() && area.abs()>1e-12, "围栏面积为零或顶点排列非法");
    for i in 0..n { for j in i+1..n {
        if j==i+1 || (i==0 && j==n-1) {continue;}
        let (a,b,c,d)=(&v[i],&v[(i+1)%n],&v[j],&v[(j+1)%n]);
        let separated=a.lon.max(b.lon)<c.lon.min(d.lon) || c.lon.max(d.lon)<a.lon.min(b.lon) || a.lat.max(b.lat)<c.lat.min(d.lat) || c.lat.max(d.lat)<a.lat.min(b.lat);
        anyhow::ensure!(separated || cross(a,b,c)*cross(a,b,d)>0.0 || cross(c,d,a)*cross(c,d,b)>0.0, "围栏边界不能相交");
    }}
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn polygon(rule:&str)->Polygon { Polygon {shape:"polygon".into(),rule:rule.into(),vertices:vec![Vertex{lat:30.0,lon:114.0},Vertex{lat:30.0,lon:114.01},Vertex{lat:30.01,lon:114.0}]} }
    #[test]
    fn multiple_polygons_roundtrip_without_home() {
        let items=encode(&[polygon("inclusion"),polygon("exclusion")]).unwrap();
        assert_eq!(items.len(),6); assert_eq!(items[0].seq,0);
        assert!(items.iter().all(|v|v.mission_type==FENCE && v.param1==3.0));
        let result=decode(&items).unwrap(); assert_eq!(result.len(),2); assert_eq!(result[1].rule,"exclusion");
        assert_eq!(result[0].vertices[0].lat,30.0);
    }
    #[test]
    fn rejects_invalid_geometry() {
        let mut p=polygon("inclusion"); p.vertices[1].lat=f64::NAN; assert!(encode(&[p]).is_err());
        let mut p=polygon("inclusion"); p.vertices[2]=p.vertices[0].clone(); assert!(encode(&[p]).is_err());
        let mut p=polygon("inclusion"); p.vertices=vec![Vertex{lat:0.0,lon:0.0},Vertex{lat:1.0,lon:1.0},Vertex{lat:0.0,lon:1.0},Vertex{lat:1.0,lon:0.0}]; assert!(encode(&[p]).is_err());
    }
    #[test]
    fn rejects_truncated_and_unsupported_downloads() {
        let mut items=encode(&[polygon("inclusion")]).unwrap(); items.pop(); assert!(decode(&items).is_err());
        items[0].command=MavCmd::MAV_CMD_NAV_FENCE_CIRCLE_INCLUSION; assert!(decode(&items).is_err());
    }
    #[test]
    fn timeout_releases_transfer() {
        let mut f=FenceTransfer::default(); f.state=Transfer::Count; f.deadline=Instant::now()-Duration::from_secs(1);
        assert_eq!(f.tick().unwrap()["resource"],"fence"); assert!(!f.busy());
    }
    #[test]
    fn fence_read_retries_are_bounded() {
        let conn=mavlink::connect::<MavMessage>("udpout:127.0.0.1:14599").unwrap();
        let mut f=FenceTransfer::default();f.command(&conn,json!({"type":"get_list"})).unwrap();
        for _ in 0..3 {f.retry_at=Instant::now()-Duration::from_secs(2);assert!(f.retry_tick(&conn).is_none());}
        f.retry_at=Instant::now()-Duration::from_secs(2);assert_eq!(f.retry_tick(&conn).unwrap()["type"],"upload_error");assert!(!f.busy());
    }
    #[test]
    fn action_readback_checks_value_and_source() {
        let conn=mavlink::connect::<MavMessage>("udpout:127.0.0.1:14599").unwrap();
        let mut f=FenceTransfer::default();
        f.command(&conn,json!({"type":"set_action","action":2})).unwrap();
        let msg=MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {param_id:mavlink::types::CharArray::from("FENCE_ACTION"),param_value:2.0,..Default::default()});
        assert!(f.handle(&conn,MavHeader{system_id:9,component_id:1,..Default::default()},&msg).unwrap().is_none());
        assert!(f.busy());
        let ev=f.handle(&conn,MavHeader{system_id:1,component_id:1,..Default::default()},&msg).unwrap().unwrap();
        assert_eq!(ev["type"],"action_complete"); assert!(!f.busy());
        f.state=Transfer::Action {expected:Some(3)};
        assert!(f.handle(&conn,MavHeader{system_id:1,component_id:1,..Default::default()},&msg).is_err());
    }
    #[test]
    fn runtime_fence_enabled_does_not_interrupt_transfer() {
        let conn=mavlink::connect::<MavMessage>("udpout:127.0.0.1:14599").unwrap();
        let mut f=FenceTransfer::default(); f.state=Transfer::Count;
        let flag=MavSysStatusSensor::from_bits_truncate(1<<20);
        let mut status=SYS_STATUS_DATA {onboard_control_sensors_present:flag,onboard_control_sensors_enabled:flag,onboard_control_sensors_health:flag,..Default::default()};
        let h=MavHeader {system_id:1,component_id:1,..Default::default()};
        assert!(f.handle(&conn,h,&MavMessage::SYS_STATUS(status.clone())).unwrap().is_none());
        assert!(f.busy());
        f.state=Transfer::Enable {enabled:false,acknowledged:false};
        status.onboard_control_sensors_enabled=MavSysStatusSensor::empty();
        assert!(f.handle(&conn,h,&MavMessage::SYS_STATUS(status.clone())).unwrap().is_none());
        let ack=MavMessage::COMMAND_ACK(COMMAND_ACK_DATA {command:MavCmd::MAV_CMD_DO_FENCE_ENABLE,result:MavResult::MAV_RESULT_ACCEPTED,..Default::default()});
        f.handle(&conn,h,&ack).unwrap();
        status.onboard_control_sensors_enabled=flag;
        assert!(f.handle(&conn,h,&MavMessage::SYS_STATUS(status.clone())).unwrap().is_none());
        assert!(f.busy());
        status.onboard_control_sensors_enabled=MavSysStatusSensor::empty();
        assert_eq!(f.handle(&conn,h,&MavMessage::SYS_STATUS(status.clone())).unwrap().unwrap()["enabled"],false);
        assert!(!f.busy());
        status.onboard_control_sensors_present=MavSysStatusSensor::empty();
        assert!(f.handle(&conn,h,&MavMessage::SYS_STATUS(status)).unwrap().is_none());
    }
    #[test]
    fn home_requires_ack_then_matching_readback() {
        let conn=mavlink::connect::<MavMessage>("udpout:127.0.0.1:14599").unwrap();
        let mut f=FenceTransfer::default();
        f.command(&conn,json!({"type":"set_home","lat":30.0,"lon":114.0,"alt":25.0})).unwrap();
        let home=MavMessage::HOME_POSITION(HOME_POSITION_DATA {latitude:300000000,longitude:1140000000,altitude:25000,..Default::default()});
        let h=MavHeader{system_id:1,component_id:1,..Default::default()};
        assert_eq!(f.handle(&conn,h,&home).unwrap().unwrap()["confirmed"],false); assert!(f.busy());
        let ack=MavMessage::COMMAND_ACK(COMMAND_ACK_DATA {command:MavCmd::MAV_CMD_DO_SET_HOME,result:MavResult::MAV_RESULT_ACCEPTED,..Default::default()});
        f.handle(&conn,h,&ack).unwrap();
        assert_eq!(f.handle(&conn,h,&home).unwrap().unwrap()["confirmed"],true); assert!(!f.busy());
        assert!(f.command(&conn,json!({"type":"set_home","lat":91,"lon":114,"alt":25})).is_err());
        assert!(f.command(&conn,json!({"type":"set_action","action":6})).is_err());
    }
}
