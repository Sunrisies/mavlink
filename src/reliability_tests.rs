use crate::mavlink_actor::*;
use mavlink::{MavConnection, MavHeader, MavlinkVersion, dialects::ardupilotmega::*};
use std::{net::UdpSocket, sync::Arc, time::Instant};
use tokio::sync::mpsc;
pub fn point() -> Waypoint {
    Waypoint {
        seq: 0,
        lat: 30.0,
        lon: 114.0,
        alt: 50.0,
        action: "none".into(),
        hold_time_s: 0.0,
        speed_m_s: None,
    }
}
pub fn connection() -> (
    Arc<Box<dyn MavConnection<MavMessage> + Send + Sync>>,
    UdpSocket,
) {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.set_nonblocking(true).unwrap();
    let mut conn =
        mavlink::connect::<MavMessage>(&format!("udpout:{}", socket.local_addr().unwrap()))
            .unwrap();
    conn.set_protocol_version(MavlinkVersion::V2);
    (Arc::new(Box::new(conn)), socket)
}
pub fn packets(socket: &UdpSocket) -> Vec<MavMessage> {
    let mut result = Vec::new();
    let mut buffer = [0u8; 2048];
    while let Ok(n) = socket.recv(&mut buffer) {
        let mut reader = mavlink::MavlinkReader::new(std::io::Cursor::new(&buffer[..n]));
        if let Ok((_, msg)) = reader.read_message::<MavMessage>(MavlinkVersion::V2) {
            result.push(msg);
        }
    }
    result
}
#[test]
fn native_rover_tasks_roundtrip_and_validate() {
    let mut first = point();
    first.action = "hold".into();
    first.hold_time_s = 10.0;
    first.speed_m_s = Some(2.5);
    let mut last = point();
    last.seq = 1;
    last.lon += 0.01;
    last.action = "rtl".into();
    let plan = crate::mission_plan::compile(&[first, last]).unwrap();
    assert_eq!(plan.items.len(), 5);
    assert_eq!(plan.items[2].command, MavCmd::MAV_CMD_DO_CHANGE_SPEED);
    assert_eq!(plan.items[4].command, MavCmd::MAV_CMD_NAV_RETURN_TO_LAUNCH);
    let mut points = Vec::new();
    for item in &plan.items {
        crate::mission_plan::append_download(&mut points, item).unwrap();
    }
    assert_eq!(points.len(), 2);
    assert_eq!(points[0].hold_time_s, 10.0);
    assert_eq!(points[0].speed_m_s, Some(2.5));
    assert_eq!(points[1].action, "rtl");
    let mut invalid = point();
    invalid.action = "manual".into();
    assert!(crate::mission_plan::compile(&[invalid]).is_err());
    let mut invalid = point();
    invalid.lat = 91.0;
    assert!(crate::mission_plan::compile(&[invalid]).is_err());
}
#[test]
fn compile_120_and_500_points_keeps_counts_and_mapping() {
    for n in [120, 500] {
        let points: Vec<_> = (0..n)
            .map(|i| {
                let mut p = point();
                p.seq = i;
                p.lon += f64::from(i) / 100000.0;
                p
            })
            .collect();
        let start = Instant::now();
        let compiled = crate::mission_plan::compile(&points).unwrap();
        eprintln!("compile {n} points: {:?}", start.elapsed());
        assert_eq!(compiled.items.len(), usize::from(n) + 1);
        assert_eq!(compiled.business.last(), Some(&Some(n - 1)));
    }
}
#[tokio::test]
async fn repeated_request_id_does_not_repeat_upload_after_success() {
    let (conn, socket) = connection();
    let (events, _) = mpsc::channel(32);
    let actor = MavlinkActor::new(conn, events);
    let (tx, rx) = mpsc::channel(32);
    let begin = || MavlinkActorMessage::Request {
        id: "same-request".into(),
        resource: "mission".into(),
        operation: "set_list".into(),
        command: Box::new(MavlinkActorMessage::SetWaypointList {
            waypoints: vec![point()],
        }),
    };
    tx.send(begin()).await.unwrap();
    let h = MavHeader {
        system_id: 1,
        component_id: 1,
        ..Default::default()
    };
    for seq in [0, 1] {
        tx.send(MavlinkActorMessage::MavlinkMessage(Box::new((
            h,
            MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
                seq,
                ..Default::default()
            }),
        ))))
        .await
        .unwrap();
    }
    tx.send(MavlinkActorMessage::MavlinkMessage(Box::new((
        h,
        MavMessage::MISSION_ACK(MISSION_ACK_DATA {
            mavtype: MavMissionResult::MAV_MISSION_ACCEPTED,
            ..Default::default()
        }),
    ))))
    .await
    .unwrap();
    tx.send(begin()).await.unwrap();
    tx.send(MavlinkActorMessage::ConnectionLost).await.unwrap();
    let (_, pending) = actor.run(rx).await.unwrap();
    assert!(!pending.is_empty());
    assert_eq!(
        packets(&socket)
            .iter()
            .filter(|m| matches!(m, MavMessage::MISSION_COUNT(_)))
            .count(),
        1
    );
}
