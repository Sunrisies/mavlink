<script setup lang="ts">
import { ref, reactive, computed, onMounted, onBeforeUnmount, nextTick } from "vue"
import MapPanel from "./components/MapPanel.vue"
import FencePanel from "./components/FencePanel.vue"
import type { FencePolygon } from "./components/FencePanel.vue"
import TelemetryPanel from "./components/TelemetryPanel.vue"
import FlightControls from "./components/FlightControls.vue"
import WaypointPanel from "./components/WaypointPanel.vue"
import AlertPanel from "./components/AlertPanel.vue"
import { useAlerts } from "./composables/useAlerts"
import { useMqtt } from "./composables/useMqtt"
import { useTransferStats } from './composables/useTransferStats'
import { createOperationFeedback } from './composables/useOperationFeedback'
import type { Waypoint, RouteType, WaypointAction } from "./types"

// ========== 航线状态 ==========
const routeType = ref<RouteType>("route")
const missionName = ref("")
const isLoadingWaypoints = ref(false)
const isFetchRequested = ref(false)
const randomWaypointCount = ref(10)
const waypointsMap = ref<Map<number, Waypoint>>(new Map())
const mapPanel=ref<InstanceType<typeof MapPanel> | null>(null)
const pendingDownloaded=new Map<number,Waypoint>()
const receivedSequences=new Set<number>()
let downloadRenderTimer:ReturnType<typeof setTimeout> | undefined
function flushDownloaded() {
  clearTimeout(downloadRenderTimer);downloadRenderTimer=undefined
  for(const [seq,wp] of pendingDownloaded)waypointsMap.value.set(seq,wp)
  pendingDownloaded.clear()
}
function fitRoute(){void nextTick(()=>mapPanel.value?.renderWaypointsOnMap(true))}
const isAddMode = ref(false)
let addModeTimer: NodeJS.Timeout | null = null
// 指点航行模式：开启后点地图直接发 goto，而非添加航点
const isGotoMode = ref(false)
const fencePanel = ref<InstanceType<typeof FencePanel> | null>(null)
const fenceDrawing = ref(false)
const fencePolygons = ref<FencePolygon[]>([])
const fenceEnabled = ref<boolean | null>(null)
const fenceHealth = ref<boolean | null>(null)
const fenceStateReceived = ref(0)
const fenceClock = ref(Date.now())
let fenceClockTimer:ReturnType<typeof setInterval> | undefined
const fenceStateFresh=computed(()=>connectionStatus.value==='online' && fenceStateReceived.value>0 && fenceClock.value-fenceStateReceived.value<5000)
const fenceEnabledLabel=computed(()=>!fenceStateFresh.value ? '未知 / 等待更新' : fenceEnabled.value===null ? '未报告' : fenceEnabled.value ? '已开启' : '已关闭')
const workspace = ref<'mission' | 'fence'>('mission')
function selectWorkspace(value: 'mission' | 'fence') {
  workspace.value=value
  isAddMode.value=false
  isGotoMode.value=false
  fencePanel.value?.pauseDrawing()
}
const homePosition = ref<{lat:number;lon:number;alt:number} | null>(null)
// 飞控正在跟随的当前航点序号（来自 current_wp 事件）
const currentWp = ref<number | null>(null)

const isTaskRoute = computed(() => routeType.value === "task")

// ========== 通知 ==========
const notification = reactive({ visible: false, message: "", type: "info" as "info" | "success" | "warning" | "error" })
let notifyTimer: NodeJS.Timeout | null = null
function showNotify(message: string, type: "info" | "success" | "warning" | "error" = "info", duration = 4000) {
  if(type==='info' && notification.visible && notification.type==='success') return
  notification.message = message
  notification.type = type
  notification.visible = true
  if (notifyTimer) clearTimeout(notifyTimer)
  notifyTimer = setTimeout(() => { notification.visible = false }, duration)
}

// ========== MQTT ==========
const {expanded:alertsExpanded,showAll:showAllAlerts,unread:unreadAlerts,visible:visibleAlerts,receive:receiveAlert,toggle:toggleAlerts,clear:clearAlerts,markRead:markAlertsRead}=useAlerts()
const operations=createOperationFeedback(showNotify,(resource,operation,error)=>{
  if(resource==='fence') {fencePanel.value?.receive({resource,type:'upload_error',error});return}
  if(operation==='get_list'){downloadStats.stop();isFetchRequested.value=false;isLoadingWaypoints.value=false;waypointStats.status=error}
  if(operation==='set_list'){missionUpload.active=false;missionUpload.status=error}
})
const { connectionStatus, telemetry, missionUpload, waypointStats, deviceStatus, sendCommand:publishCommand, connectMQTT } =
  useMqtt(handleWaypointMessage, handleUploadMessage, receiveAlert,operations.receive)
function sendCommand(command:any):boolean {
  if(!operations.start(command))return false
  if(!publishCommand(command)){operations.cancel(command,'请求未发送，请检查连接');return false}
  return true
}
const downloadStats=useTransferStats(waypointStats)

// ========== 航线消息处理 ==========
function handleWaypointMessage(msg: any) {
  if (msg.resource === "fence") { fencePanel.value?.receive(msg); return }
  if (msg.type === "waypoint_download_start") {
    if (!isFetchRequested.value) return
    isLoadingWaypoints.value = true
    downloadStats.start()
    waypointsMap.value.clear()
    clearTimeout(downloadRenderTimer);downloadRenderTimer=undefined;pendingDownloaded.clear();receivedSequences.clear()
    if (typeof msg.name === "string" && msg.name) missionName.value = msg.name
    if (msg.route_type === "task" || msg.route_type==='route') routeType.value = msg.route_type
    waypointStats.status = (Number(msg.total) || 0) === 0
      ? "正在读取空航线..."
      : `正在读取航线（共 ${msg.total} 个航点）...`
    return
  }

  if (msg.type === "waypoints_complete") {
    if (!isLoadingWaypoints.value) return
    if(msg.route_type==='task'||msg.route_type==='route')routeType.value=msg.route_type
    clearTimeout(downloadRenderTimer);downloadRenderTimer=undefined;pendingDownloaded.clear()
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
    downloadStats.stop(waypointsMap.value.size)
    fitRoute()
    isLoadingWaypoints.value = false
    isFetchRequested.value = false
    waypointStats.status = `✅ 完成！共 ${waypointsMap.value.size} 个航点`
    return
  }

  if (msg.type === "current_wp") {
    if (typeof msg.seq === "number") {
      currentWp.value = msg.business_seq ?? msg.seq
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
      pendingDownloaded.set(wp.seq, {
        seq: wp.seq,
        lat: wp.lat,
        lon: wp.lon,
        alt: Number(wp.alt) || 0,
        action: wp.action || "none",
        hold_time_s: Number(wp.hold_time_s) || 0,
        speed_m_s: wp.speed_m_s ?? null
      })
      receivedSequences.add(wp.seq)
      downloadStats.update(receivedSequences.size)
      downloadRenderTimer ??= setTimeout(flushDownloaded,100)
    }
  }
}

function handleUploadMessage(msg: any) {
  if(msg.resource==='fence' && msg.type==='fence_enabled') {
    fenceEnabled.value=typeof msg.enabled==='boolean' ? msg.enabled : null
    fenceHealth.value=typeof msg.healthy==='boolean' ? msg.healthy : null
    fenceStateReceived.value=Date.now();return
  }
  if (msg.resource === "fence") { fencePanel.value?.receive(msg); return }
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
  if (fenceDrawing.value) { fencePanel.value?.addVertex(lat, lon); return }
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
  downloadStats.reset()
  waypointStats.status = "✅ 已清除网页端航线（未修改飞控）"
  showNotify('已清除网页航线，飞控航线未修改','success')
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
  downloadStats.reset()
  waypointStats.status = missionUpload.active
    ? "读取请求已发送，等待当前航线写入完成..."
    : "正在请求航线数据..."
  if(!sendCommand({ type: "get_list" })) {
    isFetchRequested.value=false
    waypointStats.status='❌ 读取请求发送失败'
  }
}

function stopFetch() {
  if (!isFetchRequested.value) return
  flushDownloaded()
  operations.cancel({type:'get_list'},'用户停止读取','info')
  sendCommand({type:'cancel_operation'})
  downloadStats.stop()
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
  waypointStats.status = `✅ 已随机生成 ${count} 个航点`
  fitRoute()
  showNotify(`已生成 ${count} 个航点，尚未写入飞控`,'success')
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
  fenceClockTimer=setInterval(()=>fenceClock.value=Date.now(),1000)
  connectMQTT()
})

onBeforeUnmount(() => {
  clearTimeout(downloadRenderTimer)
  clearInterval(fenceClockTimer)
  operations.dispose()
  if(notifyTimer)clearTimeout(notifyTimer)
  if (addModeTimer) clearTimeout(addModeTimer)
})
</script>

<template>
  <div class="h-full w-full relative">
    <MapPanel
      ref="mapPanel"
      :fences="fencePolygons"
      :home="homePosition"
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
      <div class="rounded-lg border border-white/[0.06] bg-white/[0.04] px-3 py-2 flex items-center justify-between text-xs">
        <span class="text-white/50">电子围栏</span>
        <span :class="!fenceStateFresh || fenceEnabled===null ? 'text-white/45' : fenceEnabled ? 'text-emerald-400' : 'text-amber-300'">{{ fenceEnabledLabel }}<span v-if="fenceStateFresh && fenceEnabled && fenceHealth===false" class="text-red-400 ml-2">状态异常</span></span>
      </div>
      <TelemetryPanel :telemetry="telemetry" />
      <details class="rounded-lg border border-white/[0.06] bg-white/[0.04] text-white/75 text-xs">
        <summary class="cursor-pointer px-3 py-2">围栏经纬度详情 <span class="text-white/40 ml-1">{{ fencePolygons.length }} 个区域</span></summary>
        <div class="max-h-[28vh] overflow-auto px-3 pb-2">
          <p class="text-[10px] text-white/40 mb-2">当前地图数据（含未写入编辑）；读取飞控围栏可刷新保存结果。</p>
          <p v-if="!fencePolygons.length" class="text-white/45 py-2">暂无坐标，请读取或绘制围栏。</p>
          <div v-for="(polygon,index) in fencePolygons" :key="index" class="mb-3">
            <h4 class="font-medium mb-1" :class="polygon.rule==='inclusion' ? 'text-emerald-300' : 'text-red-300'">区域 {{ index+1 }} · {{ polygon.rule==='inclusion' ? '允许区' : '禁止区' }} · {{ polygon.vertices.length }} 点</h4>
            <table class="w-full text-[10px] text-left tabular-nums"><thead class="text-white/40"><tr><th class="py-1">顶点</th><th>纬度</th><th>经度</th></tr></thead><tbody>
              <tr v-for="(point,i) in polygon.vertices" :key="i" class="border-t border-white/5"><td class="py-1">{{ i+1 }}</td><td>{{ point.lat.toFixed(7) }}</td><td>{{ point.lon.toFixed(7) }}</td></tr>
            </tbody></table>
          </div>
        </div>
      </details>
    </div>

    <!-- 左下角：独立告警浮层，给地图比例尺留出底部空间 -->
    <div class="absolute left-3 bottom-16 z-[999] w-[340px] max-w-[calc(100vw-24px)] rounded-xl bg-black/85 backdrop-blur-xl border border-white/[0.08] shadow-2xl">
      <AlertPanel :alerts="visibleAlerts" :expanded="alertsExpanded" :unread="unreadAlerts" :show-all="showAllAlerts" @toggle="toggleAlerts" @clear="clearAlerts" @read="markAlertsRead" @update:show-all="(v) => showAllAlerts = v" />
    </div>

    <!-- 右侧：操作控制 -->
    <div class="control-dock absolute top-3 right-3 z-[999] w-[380px] max-w-[calc(100vw-24px)] max-h-[calc(100vh-24px)] flex flex-col gap-3 p-3 rounded-2xl bg-black/80 backdrop-blur-xl border border-white/[0.08] shadow-2xl overflow-hidden">
      <div class="flex items-center justify-between px-1 pt-1">
        <div><h2 class="text-sm font-semibold text-white/90">任务控制</h2><p class="text-[11px] text-white/45 mt-0.5">规划、同步与设备设置</p></div>
        <span class="text-[10px] text-emerald-300 border border-emerald-400/20 bg-emerald-400/10 rounded-full px-2 py-1">{{ workspace === 'mission' ? '航线工作区' : '围栏工作区' }}</span>
      </div>
      <!-- 通知条 -->
      <Teleport to="body">
      <div class="fixed top-5 left-1/2 -translate-x-1/2 z-[9999] w-[440px] max-w-[calc(100vw-32px)] pointer-events-none">
      <Transition name="slide">
        <div v-if="notification.visible"
          role="status" aria-live="polite"
          class="pointer-events-auto px-4 py-3 rounded-xl text-sm font-medium border shadow-2xl backdrop-blur-xl flex items-start gap-3 bg-slate-950/95"
          :class="{
            'bg-blue-500/20 border-blue-500/30 text-blue-300': notification.type === 'info',
            'bg-green-500/20 border-green-500/30 text-green-300': notification.type === 'success',
            'bg-yellow-500/20 border-yellow-500/30 text-yellow-300': notification.type === 'warning',
            'bg-red-500/20 border-red-500/30 text-red-300': notification.type === 'error'
          }">
          <span class="flex-1">{{ notification.message }}</span>
          <button aria-label="关闭操作提示" class="opacity-60 hover:opacity-100" @click="notification.visible=false">×</button>
        </div>
      </Transition>
      </div>
      </Teleport>
      <details class="flight-disclosure flex-shrink-0">
        <summary class="cursor-pointer text-xs text-white/65 px-2 py-2 rounded-lg hover:bg-white/5">飞控控制 <span class="text-white/35 ml-2">解锁 · 模式切换</span></summary>
        <FlightControls
        :disabled="missionUpload.active"
        @arm="sendCommand({ type: 'arm', arm: true })"
        @disarm="sendCommand({ type: 'arm', arm: false })"
        @set-mode="(mode) => sendCommand({ type: 'set_mode', mode })"
      />
      </details>
      <div class="grid grid-cols-2 gap-1 rounded-xl bg-white/[0.04] p-1 flex-shrink-0" role="tablist" aria-label="任务工作区">
        <button id="mission-tab" role="tab" :aria-selected="workspace==='mission'" aria-controls="mission-workspace" class="workspace-tab" :class="{'selected':workspace==='mission'}" @click="selectWorkspace('mission')">航线规划 <span class="text-[10px] opacity-60 ml-1">{{ waypointsMap.size }}</span></button>
        <button id="fence-tab" role="tab" :aria-selected="workspace==='fence'" aria-controls="fence-workspace" class="workspace-tab" :class="{'selected':workspace==='fence'}" @click="selectWorkspace('fence')">电子围栏</button>
      </div>
      <div class="workspace-content min-h-0 overflow-y-auto">
      <div id="fence-workspace" role="tabpanel" aria-labelledby="fence-tab" v-show="workspace==='fence'">
      <FencePanel ref="fencePanel" @home="(v) => homePosition = v" @command="sendCommand" @change="(v) => fencePolygons = v" @drawing="(v) => fenceDrawing = v" />
      </div>
      <div id="mission-workspace" role="tabpanel" aria-labelledby="mission-tab" v-show="workspace==='mission'">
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
  </div>
</template>

<style>
.workspace-tab { padding:9px 12px; border-radius:8px; color:#ffffff80; font-size:12px; font-weight:600; transition:background .15s,color .15s; }
.workspace-tab:hover { color:#fff; background:#ffffff08; }
.workspace-tab.selected { color:#6ee7b7; background:#10b98120; box-shadow:inset 0 0 0 1px #34d39930; }
.workspace-tab:focus-visible { outline:2px solid #34d399; outline-offset:2px; }
.workspace-content { scrollbar-width:thin; scrollbar-color:#ffffff30 transparent; }
.flight-disclosure[open] summary { margin-bottom:6px; }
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
