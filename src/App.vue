<script setup lang="ts">
import { ref, computed, onMounted, onBeforeUnmount } from "vue"
import MapPanel from "./components/MapPanel.vue"
import TelemetryPanel from "./components/TelemetryPanel.vue"
import FlightControls from "./components/FlightControls.vue"
import WaypointPanel from "./components/WaypointPanel.vue"
import { useMqtt } from "./composables/useMqtt"
import type { Waypoint, RouteType, WaypointAction } from "./types"

// ========== 航线状态 ==========
const routeType = ref<RouteType>("route")
const missionName = ref("")
const isLoadingWaypoints = ref(false)
const isFetchRequested = ref(false)
const randomWaypointCount = ref(10)
const waypointsMap = ref<Map<number, Waypoint>>(new Map())
const isAddMode = ref(false)
let addModeTimer: NodeJS.Timeout | null = null

const isTaskRoute = computed(() => routeType.value === "task")

// ========== MQTT ==========
const { connectionStatus, telemetry, missionUpload, waypointStats, sendCommand, connectMQTT } =
  useMqtt(handleWaypointMessage, handleUploadMessage)

// ========== 航线消息处理 ==========
function handleWaypointMessage(msg: any) {
  if (msg.type === "waypoint_download_start") {
    if (!isFetchRequested.value) return
    isLoadingWaypoints.value = true
    waypointsMap.value.clear()
    if (typeof msg.name === "string" && msg.name) missionName.value = msg.name
    if (msg.route_type === "task") routeType.value = "task"
    waypointStats.status = (Number(msg.total) || 0) === 0
      ? "正在读取空航线..."
      : `正在读取航线（共 ${msg.total} 个航点）...`
    return
  }

  if (msg.type === "waypoints_complete") {
    if (!isLoadingWaypoints.value) return
    if (typeof msg.name === "string" && msg.name) missionName.value = msg.name
    if (Array.isArray(msg.waypoints)) {
      waypointsMap.value.clear()
      msg.waypoints.forEach((wp: any) => {
        waypointsMap.value.set(wp.seq, {
          seq: wp.seq,
          lat: wp.lat,
          lon: wp.lon,
          alt: Number(wp.alt) || 0,
          action: wp.action || "none",
          hold_time_s: Number(wp.hold_time_s) || 0,
          speed_m_s: wp.speed_m_s ?? null
        })
      })
    }
    isLoadingWaypoints.value = false
    isFetchRequested.value = false
    waypointStats.status = `✅ 完成！共 ${waypointsMap.value.size} 个航点`
    return
  }

  if (msg.type === "waypoint") {
    if (!isLoadingWaypoints.value) return
    const wp = msg.data
    if (wp && typeof wp.seq === "number" && typeof wp.lat === "number" && typeof wp.lon === "number") {
      waypointsMap.value.set(wp.seq, {
        seq: wp.seq,
        lat: wp.lat,
        lon: wp.lon,
        alt: Number(wp.alt) || 0,
        action: wp.action || "none",
        hold_time_s: Number(wp.hold_time_s) || 0,
        speed_m_s: wp.speed_m_s ?? null
      })
      waypointStats.received = waypointsMap.value.size
    }
  }
}

function handleUploadMessage(msg: any) {
  if (typeof msg.seq === "number") {
    missionUpload.active = true
    missionUpload.requested.add(msg.seq)
    missionUpload.status = `正在写入航线（${missionUpload.requested.size}/${missionUpload.total}）`
    return
  }
  if (msg.type === "upload_complete" || msg.data === "航线写入完成") {
    missionUpload.active = false
    missionUpload.status = `✅ 航线写入完成（共 ${missionUpload.total} 个航点）`
    return
  }
  if (msg.type === "clear_complete") {
    missionUpload.active = false
    missionUpload.total = 0
    missionUpload.requested.clear()
    missionUpload.status = "✅ 航线已清除"
    waypointsMap.value.clear()
  }
}

// ========== 航点操作 ==========
function addWaypoint(lat: number, lon: number) {
  const seq = Math.max(-1, ...waypointsMap.value.keys()) + 1
  waypointsMap.value.set(seq, {
    seq, lat, lon, alt: 100,
    action: "none", hold_time_s: 0, speed_m_s: null
  })
  waypointStats.received = waypointsMap.value.size
}

function updateWaypointAction(seq: number, action: WaypointAction) {
  const wp = waypointsMap.value.get(seq)
  if (wp) {
    wp.action = action
    if (action !== "hold") wp.hold_time_s = 0
    if (action === "none") wp.speed_m_s = null
  }
}

function updateWaypointHoldTime(seq: number, value: string) {
  const wp = waypointsMap.value.get(seq)
  if (wp) wp.hold_time_s = Math.max(0, parseInt(value) || 0)
}

function updateWaypointSpeed(seq: number, value: string) {
  const wp = waypointsMap.value.get(seq)
  if (wp) {
    const num = parseFloat(value)
    wp.speed_m_s = isNaN(num) || num <= 0 ? null : num
  }
}

function clearWaypoints() {
  if (missionUpload.active || isFetchRequested.value) return
  waypointsMap.value.clear()
  waypointStats.received = 0
  waypointStats.status = "✅ 已清除网页端航线（未修改飞控）"
}

function sendWaypoints() {
  if (waypointsMap.value.size === 0) {
    alert("没有航点可发送")
    return
  }

  const waypoints = Array.from(waypointsMap.value.values())
    .sort((a, b) => a.seq - b.seq)
    .map((wp, index) => {
      const base: any = { seq: index, lat: wp.lat, lon: wp.lon, alt: wp.alt }
      if (routeType.value === "task") {
        base.action = wp.action
        base.hold_time_s = wp.hold_time_s
        base.speed_m_s = wp.speed_m_s
      }
      return base
    })

  missionUpload.active = true
  missionUpload.total = waypoints.length
  missionUpload.requested.clear()
  missionUpload.status = `正在写入航线（0/${waypoints.length}）`

  if (!sendCommand({ type: "set_list", route_type: routeType.value, name: missionName.value.trim(), data: waypoints })) {
    missionUpload.active = false
    missionUpload.status = "❌ 航线写入请求发送失败"
  }
}

function startFetch() {
  if (isFetchRequested.value) {
    waypointStats.status = "读取请求已发送，请等待当前任务完成"
    return
  }
  isFetchRequested.value = true
  waypointStats.status = missionUpload.active
    ? "读取请求已发送，等待当前航线写入完成..."
    : "正在请求航线数据..."
  sendCommand({ type: "get_list" })
}

function stopFetch() {
  if (!isFetchRequested.value) return
  isFetchRequested.value = false
  isLoadingWaypoints.value = false
  waypointStats.status = `⏹️ 已手动停止，共接收 ${waypointsMap.value.size} 个航点`
}

function generateRandom() {
  const count = Math.floor(Number(randomWaypointCount.value))
  if (!Number.isInteger(count) || count < 1 || count > 500) {
    waypointStats.status = "请输入 1～500 之间的航点数量"
    return
  }

  const center = { lat: 30.5217, lon: 114.3948 }
  const latRadius = 0.01
  const lonRadius = 0.01

  waypointsMap.value.clear()
  for (let i = 0; i < count; i++) {
    waypointsMap.value.set(i, {
      seq: i,
      lat: center.lat + (Math.random() * 2 - 1) * latRadius,
      lon: center.lon + (Math.random() * 2 - 1) * lonRadius,
      alt: 100,
      action: "none",
      hold_time_s: 0,
      speed_m_s: null
    })
  }
  waypointStats.received = count
  waypointStats.status = `✅ 已随机生成 ${count} 个航点`
}

function toggleAddMode() {
  isAddMode.value = !isAddMode.value
  if (isAddMode.value) {
    waypointStats.status = "点击地图添加航点，点击[停止添加]退出"
  } else {
    waypointStats.status = "已退出添加航点模式"
  }
}

// ========== 生命周期 ==========
onMounted(() => {
  connectMQTT()
})

onBeforeUnmount(() => {
  if (addModeTimer) clearTimeout(addModeTimer)
})
</script>

<template>
  <div class="h-full w-full relative">
    <MapPanel
      :waypoints="waypointsMap"
      :is-task-route="isTaskRoute"
      @add-waypoint="addWaypoint"
    />

    <!-- 左侧：实时遥测数据 -->
    <div class="panel panel-left">
      <div class="connection-bar">
        <span class="connection-dot" :class="connectionStatus"></span>
        <span class="connection-text">
          {{ connectionStatus === "online" ? "已连接" : connectionStatus === "connecting" ? "连接中" : "未连接" }}
        </span>
      </div>
      <TelemetryPanel :telemetry="telemetry" />
    </div>

    <!-- 右侧：操作控制 -->
    <div class="panel panel-right">
      <div class="flex-1 flex flex-col gap-3 overflow-y-auto pr-1 custom-scrollbar">
        <FlightControls
          :disabled="missionUpload.active"
          @arm="sendCommand({ type: 'arm', arm: true })"
          @disarm="sendCommand({ type: 'arm', arm: false })"
          @set-mode="(mode) => sendCommand({ type: 'set_mode', mode })"
        />
        <WaypointPanel
          :waypoints="waypointsMap"
          :route-type="routeType"
          :mission-name="missionName"
          :mission-upload="missionUpload"
          :waypoint-stats="waypointStats"
          :is-fetch-requested="isFetchRequested"
          :is-loading-waypoints="isLoadingWaypoints"
          :random-waypoint-count="randomWaypointCount"
          :is-add-mode="isAddMode"
          @update:route-type="(v) => (routeType = v)"
          @update:mission-name="(v) => (missionName = v)"
          @update:random-waypoint-count="(v) => (randomWaypointCount = v)"
          @update-waypoint-action="updateWaypointAction"
          @update-waypoint-hold-time="updateWaypointHoldTime"
          @update-waypoint-speed="updateWaypointSpeed"
          @clear-waypoints="clearWaypoints"
          @send-waypoints="sendWaypoints"
          @start-fetch="startFetch"
          @stop-fetch="stopFetch"
          @generate-random="generateRandom"
          @toggle-add-mode="toggleAddMode"
        />
      </div>
    </div>
  </div>
</template>

<style>
.panel {
  position: absolute;
  z-index: 999;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px;
  background: rgba(10, 15, 25, 0.88);
  backdrop-filter: blur(16px);
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 14px;
  box-shadow: 0 8px 32px rgba(0, 0, 0, 0.4);
}

.panel-left {
  top: 12px;
  left: 12px;
  width: 360px;
  max-height: calc(100vh - 24px);
}

.panel-right {
  top: 12px;
  right: 12px;
  width: 360px;
  max-height: calc(100vh - 24px);
}

.connection-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 10px;
  background: rgba(255, 255, 255, 0.03);
  border-radius: 8px;
  border: 1px solid rgba(255, 255, 255, 0.05);
}

.connection-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  flex-shrink: 0;
}

.connection-dot.online {
  background: #22c55e;
  box-shadow: 0 0 6px #22c55e80;
}

.connection-dot.connecting {
  background: #f97316;
  box-shadow: 0 0 6px #f9731680;
  animation: pulse 1.5s infinite;
}

.connection-dot.offline,
.connection-dot.error {
  background: #6b7280;
}

@keyframes pulse {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.4; }
}

.connection-text {
  font-size: 12px;
  color: rgba(255, 255, 255, 0.5);
  font-weight: 500;
}

.custom-scrollbar::-webkit-scrollbar {
  width: 4px;
}

.custom-scrollbar::-webkit-scrollbar-track {
  background: transparent;
}

.custom-scrollbar::-webkit-scrollbar-thumb {
  background: rgba(255, 255, 255, 0.12);
  border-radius: 2px;
}
</style>
