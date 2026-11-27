<script setup lang="ts">
import { ref, reactive, computed, onMounted, onBeforeUnmount } from "vue"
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
// 指点航行模式：开启后点地图直接发 goto，而非添加航点
const isGotoMode = ref(false)
// 飞控正在跟随的当前航点序号（来自 current_wp 事件）
const currentWp = ref<number | null>(null)

const isTaskRoute = computed(() => routeType.value === "task")

// ========== 通知 ==========
const notification = reactive({ visible: false, message: "", type: "info" as "info" | "success" | "warning" | "error" })
let notifyTimer: NodeJS.Timeout | null = null
function showNotify(message: string, type: "info" | "success" | "warning" | "error" = "info", duration = 4000) {
  notification.message = message
  notification.type = type
  notification.visible = true
  if (notifyTimer) clearTimeout(notifyTimer)
  notifyTimer = setTimeout(() => { notification.visible = false }, duration)
}

// ========== MQTT ==========
const { connectionStatus, telemetry, missionUpload, waypointStats, deviceStatus, sendCommand, connectMQTT } =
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

  if (msg.type === "current_wp") {
    if (typeof msg.seq === "number") {
      currentWp.value = msg.seq
      waypointStats.status = `📍 跟随中：航点 ${msg.seq}`
    }
    return
  }
  if (msg.type === "wp_completed") {
    showNotify("✅ 航线已全部跑完", "success", 6000)
    currentWp.value = null
    waypointStats.status = "✅ 航线跑完"
    return
  }
  if (msg.type === "waypoint_reached") {
    const seq = msg.business_seq ?? msg.seq
    showNotify(`航点 ${seq} 已到达`, "info")
    return
  }
  if (msg.type === "action_executed") {
    const actionMap: Record<string, string> = { hold: "停留等待", manual: "手动接管", rtl: "返航" }
    showNotify(`航点 ${msg.business_seq} → ${actionMap[msg.action] ?? msg.action}`, "warning")
    return
  }
  if (msg.type === "task_complete") {
    showNotify(`任务完成: ${msg.reason}`, "success", 6000)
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
  if (msg.type === "upload_error") {
    missionUpload.active = false
    missionUpload.status = `❌ ${msg.error || "航线参数错误"}`
  }
}

// ========== 航点操作 ==========
function toggleGotoMode() {
  isGotoMode.value = !isGotoMode.value
  if (isGotoMode.value) {
    waypointStats.status = "指点航行模式：点击地图任意位置让船开过去"
  } else {
    waypointStats.status = "已退出指点航行模式"
  }
}

function sendGoto(lat: number, lon: number) {
  const ok = sendCommand({ type: "goto", lat, lon, alt: 0 })
  if (ok) {
    showNotify(`已发送指点航行 → ${lat.toFixed(5)}, ${lon.toFixed(5)}`, "info")
  }
}

function addWaypoint(lat: number, lon: number) {
  // 指点航行模式下，地图点击 = 直接发 goto，不添加航点
  if (isGotoMode.value) {
    sendGoto(lat, lon)
    return
  }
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
    <div class="absolute top-3 left-3 z-[999] w-[340px] max-h-[calc(100vh-24px)] flex flex-col gap-2 p-3 rounded-2xl bg-black/80 backdrop-blur-xl border border-white/[0.08] shadow-2xl">
      <div class="flex items-center gap-2 px-3 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
        <span class="w-2 h-2 rounded-full flex-shrink-0" :class="{
          'bg-green-500 shadow-[0_0_6px_#22c55e80]': connectionStatus === 'online',
          'bg-orange-500 shadow-[0_0_6px_#f9731680] animate-pulse': connectionStatus === 'connecting',
          'bg-gray-500': connectionStatus === 'offline' || connectionStatus === 'error'
        }"></span>
        <span class="text-xs text-white/50 font-medium">
          {{ connectionStatus === "online" ? "已连接" : connectionStatus === "connecting" ? "连接中" : "未连接" }}
        </span>
      </div>
      <!-- 设备（飞控）在线状态：来自 thing/product/{id}/status -->
      <div v-if="deviceStatus.state !== 'unknown'"
        class="flex items-center gap-2 px-3 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
        <span class="w-2 h-2 rounded-full flex-shrink-0" :class="{
          'bg-green-500 shadow-[0_0_6px_#22c55e80]': deviceStatus.state === 'online',
          'bg-red-500 shadow-[0_0_6px_#ef444480]': deviceStatus.state === 'offline',
          'bg-yellow-500 shadow-[0_0_6px_#eab30880] animate-pulse': deviceStatus.state === 'timeout'
        }"></span>
        <span class="text-xs text-white/50 font-medium">
          设备{{ deviceStatus.state === 'online' ? '在线' : deviceStatus.state === 'offline' ? '离线' : deviceStatus.state === 'timeout' ? '心跳超时' : '未知' }}
          <span v-if="deviceStatus.mavlinkConnected" class="text-green-400/70">· 飞控已连</span>
          <span v-else class="text-white/30">· 飞控未连</span>
        </span>
      </div>
      <!-- 指点航行开关 -->
      <button @click="toggleGotoMode"
        class="w-full px-3 py-1.5 rounded-lg text-xs font-medium border transition-colors"
        :class="isGotoMode
          ? 'bg-orange-500/20 border-orange-500/40 text-orange-300'
          : 'bg-white/[0.04] border-white/[0.06] text-white/50 hover:bg-white/[0.07]'">
        {{ isGotoMode ? "🧭 指点航行中 — 点地图前往 / 点此退出" : "🧭 指点航行" }}
      </button>
      <TelemetryPanel :telemetry="telemetry" />
    </div>

    <!-- 右侧：操作控制 -->
    <div class="absolute top-3 right-3 z-[999] w-[420px] h-[calc(100vh-24px)] flex flex-col gap-2 p-3 rounded-2xl bg-black/80 backdrop-blur-xl border border-white/[0.08] shadow-2xl overflow-hidden">
      <!-- 通知条 -->
      <Transition name="slide">
        <div v-if="notification.visible"
          class="flex-shrink-0 px-3 py-2 rounded-lg text-xs font-medium border"
          :class="{
            'bg-blue-500/20 border-blue-500/30 text-blue-300': notification.type === 'info',
            'bg-green-500/20 border-green-500/30 text-green-300': notification.type === 'success',
            'bg-yellow-500/20 border-yellow-500/30 text-yellow-300': notification.type === 'warning',
            'bg-red-500/20 border-red-500/30 text-red-300': notification.type === 'error'
          }">
          {{ notification.message }}
        </div>
      </Transition>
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
</template>

<style>
.n-button {
  font-weight: 500 !important;
}
.slide-enter-active, .slide-leave-active {
  transition: all 0.3s ease;
}
.slide-enter-from {
  opacity: 0;
  transform: translateY(-8px);
}
.slide-leave-to {
  opacity: 0;
  transform: translateY(-8px);
}
</style>
