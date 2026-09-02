<script setup lang="ts">
import { computed } from "vue"
import type { Waypoint, WaypointAction, RouteType, MissionUpload, WaypointStats } from "../types"

const props = defineProps<{
  waypoints: Map<number, Waypoint>
  routeType: RouteType
  missionName: string
  missionUpload: MissionUpload
  waypointStats: WaypointStats
  isFetchRequested: boolean
  isLoadingWaypoints: boolean
  randomWaypointCount: number
  isAddMode: boolean
}>()

const emit = defineEmits<{
  "update:routeType": [value: RouteType]
  "update:missionName": [value: string]
  "update:randomWaypointCount": [value: number]
  "updateWaypointAction": [seq: number, action: WaypointAction]
  "updateWaypointHoldTime": [seq: number, value: string]
  "updateWaypointSpeed": [seq: number, value: string]
  clearWaypoints: []
  sendWaypoints: []
  startFetch: []
  stopFetch: []
  generateRandom: []
  toggleAddMode: []
}>()

const waypointActionOptions = [
  { label: "无动作", value: "none" },
  { label: "手动接管", value: "manual" },
  { label: "停留等待", value: "hold" },
  { label: "返航结束", value: "rtl" }
]

const isTaskRoute = computed(() => props.routeType === "task")

const uploadProgress = computed(() => {
  if (props.missionUpload.total === 0) return 0
  return Math.round((props.missionUpload.requested.size / props.missionUpload.total) * 100)
})

const waypointsData = computed(() => {
  return Array.from(props.waypoints.values())
    .sort((a, b) => a.seq - b.seq)
    .map((wp) => ({
      key: wp.seq,
      seq: wp.seq,
      lat: wp.lat.toFixed(6),
      lon: wp.lon.toFixed(6),
      alt: wp.alt.toFixed(2),
      action: wp.action,
      hold_time_s: wp.hold_time_s,
      speed_m_s: wp.speed_m_s !== null ? wp.speed_m_s.toFixed(1) : "--"
    }))
})

</script>

<template>
  <div>
    <!-- 航线控制栏 -->
    <div class="section-block">
      <div class="section-header">
        <svg class="w-3.5 h-3.5 opacity-50" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 20l-5.447-2.724A1 1 0 013 16.382V5.618a1 1 0 011.447-.894L9 7m0 13l6-3m-6 3V7m6 10l4.553 2.276A1 1 0 0021 18.382V7.618a1 1 0 00-.553-.894L15 4m0 13V4m0 0L9 7"/>
        </svg>
        <span>航线控制</span>
      </div>

      <!-- 类型选择 -->
      <div class="flex items-center gap-2 mb-3">
        <span class="text-xs text-white/40">类型</span>
        <n-select
          :value="routeType"
          :options="[
            { label: '纯航线', value: 'route' },
            { label: '任务航线', value: 'task' }
          ]"
          size="small"
          style="width: 110px"
          :disabled="missionUpload.active || isFetchRequested"
          @update:value="(val: RouteType) => emit('update:routeType', val)"
        />
      </div>

      <!-- 操作按钮 -->
      <div class="flex gap-1.5 mb-3 flex-wrap">
        <n-button
          @click="emit('startFetch')"
          type="primary"
          size="small"
          :disabled="isFetchRequested"
          :loading="isLoadingWaypoints"
        >
          {{ isFetchRequested ? "等待中" : "读取" }}
        </n-button>
        <n-button @click="emit('stopFetch')" size="small" :disabled="!isFetchRequested"> 停止 </n-button>
        <n-button
          @click="emit('toggleAddMode')"
          :type="isAddMode ? 'warning' : 'default'"
          size="small"
        >
          {{ isAddMode ? "停止" : "添加" }}
        </n-button>
        <n-button @click="emit('sendWaypoints')" type="success" size="small" :disabled="missionUpload.active || isFetchRequested">
          {{ missionUpload.active ? "写入中" : "发送" }}
        </n-button>
        <n-button @click="emit('clearWaypoints')" type="error" size="small" :disabled="missionUpload.active || isFetchRequested">
          清除
        </n-button>
      </div>

      <!-- 航线名称 -->
      <n-input
        :value="missionName"
        placeholder="航线名称"
        size="small"
        class="mb-3"
        :disabled="missionUpload.active || isFetchRequested"
        @update:value="(val: string) => emit('update:missionName', val)"
      />

      <!-- 随机航点 -->
      <div class="flex items-center gap-1.5 mb-3">
        <n-input-number
          :value="randomWaypointCount"
          :min="1"
          :max="500"
          :precision="0"
          :step="1"
          size="small"
          style="width: 90px"
          @update:value="(val: number | null) => emit('update:randomWaypointCount', val ?? 10)"
        />
        <n-button @click="emit('generateRandom')" size="small" type="warning" secondary>
          随机生成
        </n-button>
      </div>

      <!-- 上传进度 -->
      <div v-if="missionUpload.active" class="progress-bar mb-2">
        <div class="progress-fill" :style="{ width: uploadProgress + '%' }"></div>
        <span class="progress-text">{{ uploadProgress }}%</span>
      </div>

      <!-- 状态信息 -->
      <div v-if="missionUpload.status && !missionUpload.active" class="status-msg">{{ missionUpload.status }}</div>
      <div v-if="waypointStats.status" class="status-msg">{{ waypointStats.status }}</div>
    </div>

    <!-- 统计信息 -->
    <div class="stats-row">
      <div class="stat-item">
        <span class="stat-label">已读取</span>
        <span class="stat-value">{{ waypointStats.received }}</span>
      </div>
      <div class="stat-item">
        <span class="stat-label">耗时</span>
        <span class="stat-value">{{ waypointStats.elapsed.toFixed(1) }}s</span>
      </div>
      <div class="stat-item">
        <span class="stat-label">速率</span>
        <span class="stat-value text-orange-400">{{ waypointStats.rate.toFixed(1) }}/s</span>
      </div>
    </div>

    <!-- 航点列表 -->
    <div class="section-block mt-3">
      <div class="section-header">
        <svg class="w-3.5 h-3.5 opacity-50" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M17.657 16.657L13.414 20.9a1.998 1.998 0 01-2.827 0l-4.244-4.243a8 8 0 1111.314 0z"/>
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 11a3 3 0 11-6 0 3 3 0 016 0z"/>
        </svg>
        <span>航点列表</span>
        <span class="ml-auto text-xs text-white/30">{{ waypointsData.length }} 个</span>
      </div>

      <div class="waypoint-table-wrap">
        <table class="waypoint-table">
          <thead>
            <tr>
              <th style="width: 36px">#</th>
              <th>纬度</th>
              <th>经度</th>
              <th style="width: 52px">高度</th>
              <th v-if="isTaskRoute" style="width: 90px">动作</th>
              <th v-if="isTaskRoute" style="width: 60px">停留</th>
              <th v-if="isTaskRoute" style="width: 56px">航速</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="wp in waypointsData" :key="wp.key">
              <td class="font-mono">{{ wp.seq }}</td>
              <td class="font-mono">{{ wp.lat }}</td>
              <td class="font-mono">{{ wp.lon }}</td>
              <td>{{ wp.alt }}</td>
              <td v-if="isTaskRoute">
                <n-select
                  :value="wp.action"
                  :options="waypointActionOptions"
                  size="tiny"
                  @update:value="(val: WaypointAction) => emit('updateWaypointAction', wp.seq, val)"
                />
              </td>
              <td v-if="isTaskRoute">
                <n-input
                  :value="String(wp.hold_time_s)"
                  size="tiny"
                  :disabled="wp.action !== 'hold'"
                  placeholder="0"
                  @update:value="(val: string) => emit('updateWaypointHoldTime', wp.seq, val)"
                />
              </td>
              <td v-if="isTaskRoute">
                <n-input
                  :value="wp.speed_m_s === '--' ? '' : wp.speed_m_s"
                  size="tiny"
                  placeholder="--"
                  @update:value="(val: string) => emit('updateWaypointSpeed', wp.seq, val)"
                />
              </td>
            </tr>
            <tr v-if="waypointsData.length === 0">
              <td :colspan="isTaskRoute ? 7 : 4" class="empty-row">暂无航点数据</td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  </div>
</template>

<style scoped>
.section-block {
  background: rgba(255, 255, 255, 0.03);
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 10px;
  padding: 12px;
}

.section-header {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-bottom: 10px;
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 1px;
  color: rgba(255, 255, 255, 0.5);
}

.stats-row {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 6px;
}

.stat-item {
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 8px 4px;
  background: rgba(255, 255, 255, 0.03);
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 8px;
}

.stat-label {
  font-size: 10px;
  text-transform: uppercase;
  letter-spacing: 0.6px;
  color: rgba(255, 255, 255, 0.35);
  margin-bottom: 2px;
}

.stat-value {
  font-size: 14px;
  font-weight: 600;
  color: rgba(255, 255, 255, 0.85);
  font-family: "SF Mono", "Cascadia Code", ui-monospace, monospace;
}

.progress-bar {
  position: relative;
  height: 6px;
  background: rgba(255, 255, 255, 0.08);
  border-radius: 3px;
  overflow: hidden;
}

.progress-fill {
  height: 100%;
  background: linear-gradient(90deg, #22c55e, #16a34a);
  border-radius: 3px;
  transition: width 0.3s ease;
}

.progress-text {
  position: absolute;
  right: 0;
  top: -16px;
  font-size: 11px;
  color: #22c55e;
  font-family: "SF Mono", "Cascadia Code", ui-monospace, monospace;
}

.status-msg {
  font-size: 11px;
  color: rgba(255, 255, 255, 0.45);
  margin-top: 4px;
  line-height: 1.4;
}

.waypoint-table-wrap {
  max-height: 320px;
  overflow-y: auto;
  border-radius: 8px;
  border: 1px solid rgba(255, 255, 255, 0.06);
}

.waypoint-table-wrap::-webkit-scrollbar {
  width: 4px;
}

.waypoint-table-wrap::-webkit-scrollbar-track {
  background: transparent;
}

.waypoint-table-wrap::-webkit-scrollbar-thumb {
  background: rgba(255, 255, 255, 0.15);
  border-radius: 2px;
}

.waypoint-table {
  width: 100%;
  font-size: 11px;
  border-collapse: collapse;
}

.waypoint-table thead {
  position: sticky;
  top: 0;
  z-index: 1;
}

.waypoint-table th {
  padding: 6px 8px;
  text-align: left;
  font-size: 10px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.8px;
  color: rgba(255, 255, 255, 0.4);
  background: rgba(255, 255, 255, 0.04);
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
}

.waypoint-table td {
  padding: 5px 8px;
  color: rgba(255, 255, 255, 0.7);
  border-bottom: 1px solid rgba(255, 255, 255, 0.04);
}

.waypoint-table tbody tr:hover {
  background: rgba(255, 255, 255, 0.04);
}

.waypoint-table td.font-mono {
  font-family: "SF Mono", "Cascadia Code", ui-monospace, monospace;
  color: rgba(255, 255, 255, 0.55);
}

.empty-row {
  text-align: center;
  padding: 24px 8px !important;
  color: rgba(255, 255, 255, 0.25) !important;
}
</style>
