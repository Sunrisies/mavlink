//! Business waypoints compile to actual Rover mission commands.
use crate::mavlink_actor::{DEFAULT_TARGET_COMPONENT_ID, DEFAULT_TARGET_SYSTEM_ID, Waypoint};
use mavlink::dialects::ardupilotmega::*;
pub struct CompiledMission {
    pub items: Vec<MISSION_ITEM_INT_DATA>,
    pub business: Vec<Option<u16>>,
}
pub fn compile(points: &[Waypoint]) -> anyhow::Result<CompiledMission> {
    anyhow::ensure!(points.len() <= 500, "单次最多 500 个航点");
    let mut items = vec![MISSION_ITEM_INT_DATA {
        target_system: DEFAULT_TARGET_SYSTEM_ID,
        target_component: DEFAULT_TARGET_COMPONENT_ID,
        command: MavCmd::MAV_CMD_DO_SET_HOME,
        param1: 1.0,
        current: 1,
        autocontinue: 1,
        ..Default::default()
    }];
    let mut business = vec![None];
    for (i, wp) in points.iter().enumerate() {
        anyhow::ensure!(
            wp.lat.is_finite()
                && wp.lon.is_finite()
                && wp.alt.is_finite()
                && wp.lat.abs() <= 90.0
                && wp.lon.abs() <= 180.0,
            "航点 {} 坐标非法",
            i
        );
        anyhow::ensure!(
            matches!(wp.action.as_str(), "none" | "hold" | "rtl"),
            "航点 {} 的动作 {} 不能作为当前 Rover 的机载任务执行",
            i,
            wp.action
        );
        anyhow::ensure!(
            wp.hold_time_s.is_finite() && wp.hold_time_s >= 0.0 && wp.hold_time_s <= 32767.0,
            "停留时间超出范围"
        );
        anyhow::ensure!(
            wp.action != "rtl" || i + 1 == points.len(),
            "返航动作只能位于最后一个航点"
        );
        let mut push = |mut item: MISSION_ITEM_INT_DATA| {
            item.seq = items.len() as u16;
            item.target_system = DEFAULT_TARGET_SYSTEM_ID;
            item.target_component = DEFAULT_TARGET_COMPONENT_ID;
            item.autocontinue = 1;
            items.push(item);
            business.push(Some(i as u16));
        };
        push(MISSION_ITEM_INT_DATA {
            command: MavCmd::MAV_CMD_NAV_WAYPOINT,
            frame: MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
            x: (wp.lat * 1e7).round() as i32,
            y: (wp.lon * 1e7).round() as i32,
            z: wp.alt,
            param1: if wp.action == "hold" {
                wp.hold_time_s
            } else {
                0.0
            },
            ..Default::default()
        });
        if let Some(speed) = wp.speed_m_s {
            anyhow::ensure!(
                speed.is_finite() && speed > 0.0 && speed <= 100.0,
                "航速超出范围 0～100 m/s"
            );
            push(MISSION_ITEM_INT_DATA {
                command: MavCmd::MAV_CMD_DO_CHANGE_SPEED,
                frame: MavFrame::MAV_FRAME_MISSION,
                param1: 1.0,
                param2: speed,
                param3: -1.0,
                ..Default::default()
            });
        }
        if wp.action == "rtl" {
            push(MISSION_ITEM_INT_DATA {
                command: MavCmd::MAV_CMD_NAV_RETURN_TO_LAUNCH,
                frame: MavFrame::MAV_FRAME_MISSION,
                ..Default::default()
            });
        }
    }
    Ok(CompiledMission { items, business })
}
pub fn append_download(
    items: &mut Vec<Waypoint>,
    item: &MISSION_ITEM_INT_DATA,
) -> anyhow::Result<Option<Waypoint>> {
    if item.seq == 0 {
        return Ok(None);
    }
    match item.command {
        MavCmd::MAV_CMD_NAV_WAYPOINT | MavCmd::MAV_CMD_NAV_LOITER_TIME => {
            let wp = Waypoint {
                seq: items.len() as u16,
                lat: item.x as f64 / 1e7,
                lon: item.y as f64 / 1e7,
                alt: item.z,
                action: if item.param1 > 0.0 { "hold" } else { "none" }.into(),
                hold_time_s: item.param1.max(0.0),
                speed_m_s: None,
            };
            items.push(wp.clone());
            Ok(Some(wp))
        }
        MavCmd::MAV_CMD_DO_CHANGE_SPEED => {
            anyhow::ensure!(item.param1 == 1.0, "当前只支持地速任务");
            let wp = items
                .last_mut()
                .ok_or_else(|| anyhow::anyhow!("航速指令前没有航点"))?;
            wp.speed_m_s = Some(item.param2);
            Ok(None)
        }
        MavCmd::MAV_CMD_NAV_RETURN_TO_LAUNCH => {
            let wp = items
                .last_mut()
                .ok_or_else(|| anyhow::anyhow!("返航指令前没有航点"))?;
            wp.action = "rtl".into();
            Ok(None)
        }
        _ => anyhow::bail!(
            "当前界面无法完整读取任务指令 {:?}，请使用 Mission Planner 管理此航线",
            item.command
        ),
    }
}
