import mqtt, { type MqttClient } from "mqtt"
import { decodeNavigationTelemetry } from '../utils/navigationTelemetry'
import { ref, reactive, onUnmounted } from "vue"
import type { Telemetry, MissionUpload, WaypointStats } from "../types"

// ========== MQTT 配置 ==========
const BROKER = import.meta.env.VITE_MQTT_URL || "ws://mqtt.sunrise1024.top:8083/mqtt"
const CONFIGURED_BOAT_ID = (import.meta.env.VITE_BOAT_ID || "dev001").trim()

// 新版 DJI 风格 Topic：thing/product/{boat_id}/{category}
// boat_id 由飞控侧用 eth0 MAC 生成（如 f88e20）。这里用通配符订阅自动发现，
// 不硬编码设备 ID；发现后用它拼出 commands Topic 发布指令。
const T = "thing/product"
const TOPIC_TELEMETRY = `${T}/+/telemetry`
const TOPIC_STATUS = `${T}/+/status`
const TOPIC_WAYPOINTS_LIST = `${T}/+/waypoints/list`
const TOPIC_WAYPOINTS_UPLOAD = `${T}/+/waypoints/upload`
const TOPIC_EVENTS = `${T}/+/events`

// 心跳超时判定离线（毫秒）。设备端每 30s 发一次 heartbeat，
// 超过 60s 没收到就认为链路异常（后端也会兜底判离线，这里前端先自行提示）。
const HEARTBEAT_TIMEOUT_MS = 60_000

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

/** 从 thing/product/{boat_id}/xxx 里取出 boat_id */
function boatIdFromTopic(topic: string): string | null {
  const parts = topic.split("/")
  return parts.length >= 3 && parts[0] === "thing" && parts[1] === "product" ? parts[2] : null
}

// ========== 回调类型 ==========
export type WaypointMessageHandler = (msg: any) => void
export type UploadMessageHandler = (msg: any) => void
export type EventHandler = (ev: any) => void

export type DeviceState = "unknown" | "online" | "offline" | "timeout"

// ========== Composable ==========
export function useMqtt(
  onWaypointMsg: WaypointMessageHandler,
  onUploadMsg: UploadMessageHandler,
  onEvent?: EventHandler,
  onFeedback?: EventHandler
) {
  const connectionStatus = ref<"connecting" | "online" | "offline" | "error">("connecting")
  const lastUpdateTime = ref("--:--:--")

  // 自动发现的设备 ID（BoatID）
  const boatId = ref<string | null>(CONFIGURED_BOAT_ID)

  // 设备在线状态（来自 status Topic）
  const deviceStatus = reactive<{
    state: DeviceState
    mavlinkConnected: boolean
    bootId: string
    lastSeen: number
  }>({
    state: "unknown",
    mavlinkConnected: false,
    bootId: "",
    lastSeen: 0
  })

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
  let staleTimer: ReturnType<typeof setInterval> | null = null

  function updateLastUpdateTime() {
    const now = new Date()
    lastUpdateTime.value = now.toLocaleTimeString("zh-CN", { hour12: false })
  }

  // ========== 设备状态处理 ==========
  function processDeviceStatus(obj: any) {
    // 兼容后端两种写法：state 或 status/type 字段
    const state = (obj.state ?? obj.status ?? obj.type ?? "").toLowerCase()
    if (obj.boat_id && !boatId.value) boatId.value = obj.boat_id
    if (obj.boot_id) deviceStatus.bootId = obj.boot_id
    if (typeof obj.mavlink_connected === "boolean") {
      deviceStatus.mavlinkConnected = obj.mavlink_connected
    }
    if (obj.timestamp) deviceStatus.lastSeen = Number(obj.timestamp)
    else deviceStatus.lastSeen = Date.now()

    if (state === "online" || state === "heartbeat") {
      deviceStatus.state = "online"
    } else if (state === "offline") {
      deviceStatus.state = "offline"
    }
  }

  // 定时检查心跳是否超时（后端断了但前端 MQTT 还在时，避免一直显示在线）
  function startStaleWatch() {
    if (staleTimer) clearInterval(staleTimer)
    staleTimer = setInterval(() => {
      if (deviceStatus.state === "online" && deviceStatus.lastSeen > 0) {
        if (Date.now() - deviceStatus.lastSeen > HEARTBEAT_TIMEOUT_MS) {
          deviceStatus.state = "timeout"
        }
      }
    }, 5000)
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
          break
        case "VFR_HUD":
          if (data.airspeed !== undefined) telemetry.airspeed = extractNumber(data.airspeed)
          if (data.groundspeed !== undefined) telemetry.groundspeed = extractNumber(data.groundspeed)
          if (data.climb !== undefined) telemetry.climb = extractNumber(data.climb)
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
          Object.assign(telemetry, decodeNavigationTelemetry(data))
          break
        case "SYS_STATUS":
          if ('fence_enabled' in data) onUploadMsg({resource:'fence',type:'fence_enabled',enabled:data.fence_enabled,healthy:data.fence_healthy})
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
    const resource=commandObj.resource || (['arm','set_mode','goto'].includes(commandObj.type)?'control':'mission')
    if (!client || !client.connected) {
      console.warn("MQTT 未连接，无法发送指令")
      onFeedback?.({type:'operation_error',operation:commandObj.type,resource,error:'MQTT 未连接，请检查网络'})
      return false
    }
    if (!boatId.value) {
      console.warn("尚未发现设备（boat_id），无法发送指令")
      onFeedback?.({type:'operation_error',operation:commandObj.type,resource,error:'尚未发现设备'})
      return false
    }
    const topic = `${T}/${boatId.value}/commands`
    const payload = JSON.stringify(commandObj)
    client.publish(topic, payload, { qos: 1 }, (err) => {
      if (err) {console.error("发送指令失败", err);onFeedback?.({type:'operation_error',operation:commandObj.type,resource,error:err.message})}
      else console.log("指令已发送 →", topic, commandObj)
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
      // 用通配符订阅所有设备的各频道，自动发现 boat_id
      client!.subscribe(TOPIC_TELEMETRY, { qos: 1 })
      client!.subscribe(TOPIC_STATUS, { qos: 1 })
      client!.subscribe(TOPIC_WAYPOINTS_LIST, { qos: 1 })
      client!.subscribe(TOPIC_WAYPOINTS_UPLOAD, { qos: 1 })
      client!.subscribe(TOPIC_EVENTS, { qos: 1 })
      console.log("已订阅:", [TOPIC_TELEMETRY, TOPIC_STATUS, TOPIC_WAYPOINTS_LIST, TOPIC_WAYPOINTS_UPLOAD, TOPIC_EVENTS].join(", "))
    })
    // 按 Topic 路由，比原来靠猜 JSON 内容可靠
    client.on("message", (topic, message) => {
      const sourceId = boatIdFromTopic(topic)
      if (!sourceId || sourceId !== CONFIGURED_BOAT_ID) return
      boatId.value = CONFIGURED_BOAT_ID
      const payload = message.toString()
      try { onFeedback?.(JSON.parse(payload)) } catch { /* Non-JSON messages do not carry operation feedback. */ }

      // 设备上下线状态
      if (topic.endsWith("/status")) {
        try {
          processDeviceStatus(JSON.parse(payload))
        } catch {
          /* 忽略非 JSON 状态 */
        }
        return
      }
      // 飞控事件（STATUSTEXT 错误日志等）
      if (topic.endsWith("/events")) {
        try {
          const obj = JSON.parse(payload)
          if (obj.type==='mavlink_connected' || obj.type==='mavlink_disconnected') {
            processDeviceStatus({...obj,state:'online',mavlink_connected:obj.type==='mavlink_connected'})
          }
          if (onEvent) onEvent(obj)
        } catch {
          /* 忽略 */
        }
        return
      }
      // 航线读取结果
      if (topic.endsWith("/waypoints/list")) {
        try {
          onWaypointMsg(JSON.parse(payload))
        } catch {
          /* 忽略 */
        }
        return
      }
      // 航线写入进度
      if (topic.endsWith("/waypoints/upload")) {
        try {
          onUploadMsg(JSON.parse(payload))
        } catch {
          /* 忽略 */
        }
        return
      }
      // 其余（telemetry）按遥测处理
      if (!boatId.value) {
        const id = boatIdFromTopic(topic)
        if (id) boatId.value = id
      }
      processMavlinkMessage(payload)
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

    startStaleWatch()
  }

  onUnmounted(() => {
    if (staleTimer) clearInterval(staleTimer)
    if (client) client.end()
  })

  return {
    connectionStatus,
    lastUpdateTime,
    telemetry,
    missionUpload,
    waypointStats,
    boatId,
    deviceStatus,
    sendCommand,
    connectMQTT
  }
}
