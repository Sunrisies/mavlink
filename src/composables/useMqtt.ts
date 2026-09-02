import mqtt, { type MqttClient } from "mqtt"
import { ref, reactive } from "vue"
import type { Telemetry, MissionUpload, WaypointStats } from "../types"

const BROKER = "wss://mqtt.sunrise1024.top:8084/mqtt"
const TOPIC_MAVLINK = "mavlink/incoming"
const TOPIC_GET_LIST = "get_list"
const TOPIC_SET_LIST = "set_list"
const TOPIC_SEND = "send"

// ========== 辅助函数 ==========
function extractNumber(value: any, defaultValue: number | null = null): number | null {
  if (value === undefined || value === null) return defaultValue
  if (typeof value === "number") return value
  if (typeof value === "object") {
    if ("value" in value) return Number(value.value)
    if ("_value" in value) return Number(value._value)
    const keys = Object.keys(value)
    if (keys.length > 0 && typeof value[keys[0]] === "number") return value[keys[0]]
    const num = Number(value)
    if (!isNaN(num)) return num
  }
  if (typeof value === "string") {
    const num = Number(value)
    if (!isNaN(num)) return num
    if (value.includes("NO_GPS")) return 0
    if (value.includes("FIX_2D")) return 2
    if (value.includes("FIX_3D")) return 3
    return defaultValue
  }
  return defaultValue
}

function extractString(value: any, defaultValue: string = "---"): string {
  if (value === undefined || value === null) return defaultValue
  if (typeof value === "string") return value
  if (typeof value === "number") return value.toString()
  if (typeof value === "object") {
    if ("name" in value) return value.name
    const keys = Object.keys(value)
    if (keys.length > 0 && typeof value[keys[0]] === "string") return value[keys[0]]
    return JSON.stringify(value)
  }
  return defaultValue
}

function radToDeg(rad: number | null): string | null {
  if (rad === null || isNaN(rad)) return null
  return ((rad * 180) / Math.PI).toFixed(1)
}

// ========== 回调类型 ==========
export type WaypointMessageHandler = (msg: any) => void
export type UploadMessageHandler = (msg: any) => void

// ========== Composable ==========
export function useMqtt(
  onWaypointMsg: WaypointMessageHandler,
  onUploadMsg: UploadMessageHandler
) {
  const connectionStatus = ref<"connecting" | "online" | "offline" | "error">("connecting")
  const lastUpdateTime = ref("--:--:--")

  const telemetry = reactive<Telemetry>({
    roll_deg: null,
    pitch_deg: null,
    yaw_deg: null,
    groundspeed: null,
    airspeed: null,
    heading: null,
    climb: null,
    lat: null,
    lon: null,
    relative_alt: null,
    alt_msl: null,
    voltage: null,
    current: null,
    battery_remaining: null,
    consumed: null,
    fix_type: null,
    satellites: null,
    eph: null,
    armed: false,
    mode: "---",
    ekf_flags: null,
    mission_seq: 0,
    mission_total: 0,
    current_cmd: "",
    vib: { x: 0, y: 0, z: 0 },
    temperature: null,
    press_abs: null,
    load: null
  })

  const missionUpload = reactive<MissionUpload>({
    active: false,
    total: 0,
    requested: new Set(),
    status: ""
  })

  const waypointStats = reactive<WaypointStats>({
    elapsed: 0,
    received: 0,
    rate: 0,
    status: ""
  })

  let client: MqttClient | null = null

  function updateLastUpdateTime() {
    const now = new Date()
    lastUpdateTime.value = now.toLocaleTimeString("zh-CN", { hour12: false })
  }

  // ========== 遥测消息处理 ==========
  function processMavlinkMessage(payloadStr: string) {
    try {
      const obj = JSON.parse(payloadStr)
      const msgType = obj.message_type
      const data = obj.data || {}
      switch (msgType) {
        case "ATTITUDE":
          if (data.roll !== undefined) telemetry.roll_deg = radToDeg(extractNumber(data.roll))
          if (data.pitch !== undefined) telemetry.pitch_deg = radToDeg(extractNumber(data.pitch))
          if (data.yaw !== undefined) telemetry.yaw_deg = radToDeg(extractNumber(data.yaw))
          break
        case "AHRS2":
          if (data.roll !== undefined) telemetry.roll_deg = radToDeg(extractNumber(data.roll))
          if (data.pitch !== undefined) telemetry.pitch_deg = radToDeg(extractNumber(data.pitch))
          if (data.yaw !== undefined) telemetry.yaw_deg = radToDeg(extractNumber(data.yaw))
          if (data.altitude !== undefined) telemetry.relative_alt = extractNumber(data.altitude)! * 1000
          break
        case "VFR_HUD":
          if (data.airspeed !== undefined) telemetry.airspeed = extractNumber(data.airspeed)
          if (data.groundspeed !== undefined) telemetry.groundspeed = extractNumber(data.groundspeed)
          if (data.heading !== undefined) telemetry.heading = extractNumber(data.heading)
          if (data.climb !== undefined) telemetry.climb = extractNumber(data.climb)
          if (data.alt !== undefined) telemetry.relative_alt = extractNumber(data.alt)! * 1000
          break
        case "GLOBAL_POSITION_INT":
          if (data.lat !== undefined) {
            let latVal = extractNumber(data.lat)
            if (latVal !== null) telemetry.lat = latVal
          }
          if (data.lon !== undefined) {
            let lonVal = extractNumber(data.lon)
            if (lonVal !== null) telemetry.lon = lonVal
          }
          if (data.alt !== undefined) telemetry.alt_msl = extractNumber(data.alt)
          if (data.relative_alt !== undefined) telemetry.relative_alt = extractNumber(data.relative_alt)
          if (data.hdg !== undefined) {
            const heading = extractNumber(data.hdg)
            telemetry.heading = heading === null ? null : heading / 100
          }
          break
        case "SYS_STATUS":
          if (data.voltage_battery !== undefined) telemetry.voltage = extractNumber(data.voltage_battery)
          if (data.current_battery !== undefined) telemetry.current = extractNumber(data.current_battery)
          if (data.battery_remaining !== undefined) telemetry.battery_remaining = extractNumber(data.battery_remaining)
          if (data.load !== undefined) telemetry.load = extractNumber(data.load)
          break
        case "BATTERY_STATUS":
          if (data.voltages && Array.isArray(data.voltages) && data.voltages[0] !== 65535)
            telemetry.voltage = extractNumber(data.voltages[0])
          if (data.current_battery !== undefined) telemetry.current = extractNumber(data.current_battery)
          if (data.battery_remaining !== undefined) telemetry.battery_remaining = extractNumber(data.battery_remaining)
          if (data.current_consumed !== undefined) telemetry.consumed = extractNumber(data.current_consumed)
          break
        case "GPS_RAW_INT": {
          let latVal = extractNumber(data.lat)
          let lonVal = extractNumber(data.lon)
          if (latVal !== null) telemetry.lat = latVal
          if (lonVal !== null) telemetry.lon = lonVal
          telemetry.fix_type = extractNumber(data.fix_type)
          telemetry.satellites = extractNumber(data.satellites_visible)
          telemetry.eph = extractNumber(data.eph)
          break
        }
        case "HEARTBEAT":
          if (data.is_armed !== undefined) {
            telemetry.armed = data.is_armed === true
          } else if (data.arm_status !== undefined) {
            telemetry.armed = data.arm_status === "解锁"
          } else if (data.base_mode !== undefined) {
            let baseMode = extractNumber(data.base_mode)
            if (baseMode !== null) telemetry.armed = (baseMode & 0x80) !== 0
          }
          if (data.flight_mode !== undefined) {
            telemetry.mode = extractString(data.flight_mode, "未知")
          } else if (data.mode_type !== undefined) {
            telemetry.mode = extractString(data.mode_type, "未知")
          } else if (data.custom_mode !== undefined) {
            const simpleModeMap: Record<number, string> = {
              0: "MANUAL", 1: "ACRO", 2: "ALT_HOLD", 3: "AUTO",
              4: "GUIDED", 5: "LOITER", 6: "RTL", 9: "LAND", 16: "POSHOLD"
            }
            let modeVal = extractNumber(data.custom_mode)
            if (modeVal !== null && modeVal in simpleModeMap) {
              telemetry.mode = simpleModeMap[modeVal]
            } else {
              telemetry.mode = modeVal !== null ? `模式${modeVal}` : "未知"
            }
          }
          break
        case "EKF_STATUS_REPORT":
          telemetry.ekf_flags = extractNumber(data.flags)
          break
        case "VIBRATION":
          telemetry.vib.x = extractNumber(data.vibration_x) ?? 0
          telemetry.vib.y = extractNumber(data.vibration_y) ?? 0
          telemetry.vib.z = extractNumber(data.vibration_z) ?? 0
          break
        case "SCALED_PRESSURE":
          telemetry.press_abs = extractNumber(data.press_abs)
          telemetry.temperature = extractNumber(data.temperature)
          break
        case "MISSION_CURRENT":
          telemetry.mission_seq = extractNumber(data.seq) ?? 0
          break
        case "MISSION_COUNT":
          telemetry.mission_total = extractNumber(data.count) ?? 0
          break
        case "MISSION_ITEM_INT":
          if (data.seq !== undefined && data.command !== undefined) {
            telemetry.current_cmd = `cmd:${extractNumber(data.command)} seq:${extractNumber(data.seq)}`
          }
          break
        default:
          break
      }
      updateLastUpdateTime()
    } catch (e) {
      console.warn("遥测解析错误", e, payloadStr)
    }
  }

  // ========== 发送指令 ==========
  function sendCommand(commandObj: any): boolean {
    if (!client || !client.connected) {
      console.warn("MQTT 未连接，无法发送指令")
      alert("MQTT 未连接，请检查网络")
      return false
    }
    const payload = JSON.stringify(commandObj)
    client.publish(TOPIC_SEND, payload, { qos: 1 }, (err) => {
      if (err) console.error("发送指令失败", err)
      else console.log("指令已发送", commandObj)
    })
    return true
  }

  // ========== MQTT 连接 ==========
  function connectMQTT() {
    const options = {
      keepalive: 60,
      reconnectPeriod: 3000,
      connectTimeout: 10000,
      clientId: `mav_dash_${Math.random().toString(16).substr(2, 8)}`
    }

    client = mqtt.connect(BROKER, options)
    client.on("connect", () => {
      connectionStatus.value = "online"
      client!.subscribe(TOPIC_MAVLINK, { qos: 1 })
      client!.subscribe(TOPIC_GET_LIST, { qos: 1 })
      client!.subscribe(TOPIC_SET_LIST, { qos: 1 })
      console.log(`已订阅 ${TOPIC_MAVLINK}、${TOPIC_GET_LIST} 和 ${TOPIC_SET_LIST}`)
    })
    client.on("message", (_topic, message) => {
      const payload = message.toString()
      try {
        const obj = JSON.parse(payload)
        // 根据消息内容判断是航线还是上传消息
        if (obj.type === "waypoint_download_start" || obj.type === "waypoints_complete" || obj.type === "waypoint" || obj.type === "waypoint_reached" || obj.type === "action_executed" || obj.type === "task_complete") {
          onWaypointMsg(obj)
        } else if (obj.type === "upload_complete" || obj.type === "clear_complete" || obj.type === "upload_error" || obj.data === "航线写入完成" || typeof obj.seq === "number") {
          onUploadMsg(obj)
        } else {
          // 其他 JSON 消息（遥测数据）
          processMavlinkMessage(payload)
        }
      } catch {
        // 不是 JSON，交给遥测处理
        processMavlinkMessage(payload)
      }
    })
    client.on("error", (err) => {
      console.error(err)
      connectionStatus.value = "error"
    })
    client.on("close", () => {
      connectionStatus.value = "offline"
    })
    client.on("reconnect", () => {
      connectionStatus.value = "connecting"
    })
  }

  return {
    connectionStatus,
    lastUpdateTime,
    telemetry,
    missionUpload,
    waypointStats,
    sendCommand,
    connectMQTT
  }
}
