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
  { label: "手动接管（当前 Rover 任务不支持）", value: "manual", disabled:true },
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
  <div class="flex flex-col flex-1 min-h-0 gap-2">
    <!-- 航线控制栏 -->
    <div class="rounded-xl bg-white/[0.04] border border-white/[0.06] p-3 flex-shrink-0">
      <div class="flex items-center gap-2 mb-2.5">
        <svg class="w-3.5 h-3.5 text-white/40" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 20l-5.447-2.724A1 1 0 013 16.382V5.618a1 1 0 011.447-.894L9 7m0 13l6-3m-6 3V7m6 10l4.553 2.276A1 1 0 0021 18.382V7.618a1 1 0 00-.553-.894L15 4m0 13V4m0 0L9 7"/>
        </svg>
        <span class="text-[11px] font-semibold uppercase tracking-wider text-white/50">航线控制</span>
      </div>

      <!-- 类型选择 -->
      <div class="flex items-center gap-2 mb-2.5">
        <span class="text-[11px] text-white/40 w-8">类型</span>
        <n-select
          :value="routeType"
          :options="[{ label: '纯航线', value: 'route' }, { label: '任务航线', value: 'task' }]"
          size="small"
          class="flex-1"
          :disabled="missionUpload.active || isFetchRequested"
          @update:value="(val: RouteType) => emit('update:routeType', val)"
        />
      </div>

      <!-- 操作按钮 -->
      <div class="flex gap-1.5 mb-2.5 flex-wrap">
        <n-button @click="emit('startFetch')" type="primary" size="small" :disabled="isFetchRequested" :loading="isLoadingWaypoints">
          {{ isFetchRequested ? "等待中" : "读取" }}
        </n-button>
        <n-button @click="emit('stopFetch')" size="small" :disabled="!isFetchRequested">停止</n-button>
        <n-button @click="emit('toggleAddMode')" :type="isAddMode ? 'warning' : 'default'" size="small">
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
        class="mb-2.5"
        :disabled="missionUpload.active || isFetchRequested"
        @update:value="(val: string) => emit('update:missionName', val)"
      />

      <!-- 随机航点 -->
      <div class="flex items-center gap-1.5 mb-2.5">
        <n-input-number
          :value="randomWaypointCount" :min="1" :max="500" :precision="0" :step="1"
          size="small" class="w-24"
          @update:value="(val: number | null) => emit('update:randomWaypointCount', val ?? 10)"
        />
        <n-button @click="emit('generateRandom')" size="small" type="warning" secondary>随机生成</n-button>
      </div>

      <!-- 上传进度 -->
      <div v-if="missionUpload.active" class="relative h-1.5 bg-white/[0.08] rounded-full overflow-hidden mb-1">
        <div class="h-full bg-gradient-to-r from-green-500 to-green-600 rounded-full transition-all duration-300" :style="{ width: uploadProgress + '%' }"></div>
        <span class="absolute -top-4 right-0 text-[11px] text-green-400 font-mono">{{ uploadProgress }}%</span>
      </div>

      <!-- 状态信息 -->
      <div v-if="missionUpload.status && !missionUpload.active" class="text-[11px] text-white/40 leading-relaxed">{{ missionUpload.status }}</div>
      <div v-if="waypointStats.status" class="text-[11px] text-white/40 leading-relaxed">{{ waypointStats.status }}</div>
    </div>

    <!-- 统计信息 -->
    <div class="grid grid-cols-3 gap-1.5 flex-shrink-0">
      <div class="flex flex-col items-center py-2 px-1 rounded-lg bg-white/[0.04] border border-white/[0.06]">
        <span class="text-[10px] uppercase tracking-wider text-white/35 mb-0.5">已读取</span>
        <span class="text-sm font-semibold text-white/85 font-mono">{{ waypointStats.received }}</span>
      </div>
      <div class="flex flex-col items-center py-2 px-1 rounded-lg bg-white/[0.04] border border-white/[0.06]">
        <span class="text-[10px] uppercase tracking-wider text-white/35 mb-0.5">耗时</span>
        <span class="text-sm font-semibold text-white/85 font-mono">{{ waypointStats.elapsed.toFixed(1) }}s</span>
      </div>
      <div class="flex flex-col items-center py-2 px-1 rounded-lg bg-white/[0.04] border border-white/[0.06]">
        <span class="text-[10px] uppercase tracking-wider text-white/35 mb-0.5">速率</span>
        <span class="text-sm font-semibold text-orange-400 font-mono">{{ waypointStats.rate.toFixed(1) }}/s</span>
      </div>
    </div>

    <!-- 航点列表 -->
    <div class="flex flex-col flex-1 min-h-0 rounded-xl bg-white/[0.04] border border-white/[0.06] overflow-hidden">
      <!-- 固定表头 -->
      <div class="flex items-center gap-2 px-3 py-2 border-b border-white/[0.06] bg-white/[0.02] flex-shrink-0">
        <svg class="w-3.5 h-3.5 text-white/40" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M17.657 16.657L13.414 20.9a1.998 1.998 0 01-2.827 0l-4.244-4.243a8 8 0 1111.314 0z"/>
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 11a3 3 0 11-6 0 3 3 0 016 0z"/>
        </svg>
        <span class="text-[11px] font-semibold uppercase tracking-wider text-white/50">航点列表</span>
        <span class="ml-auto text-[11px] text-white/30 font-mono">{{ waypointsData.length }}</span>
      </div>

      <!-- 可滚动表格区域 -->
      <div class="flex-1 min-h-0 overflow-auto">
        <table class="w-full text-[11px] border-collapse" style="min-width: 340px">
          <thead class="sticky top-0 z-10">
            <tr class="bg-black/40">
              <th class="px-2.5 py-1.5 text-left text-[10px] font-semibold uppercase tracking-wider text-white/40">#</th>
              <th class="px-2.5 py-1.5 text-left text-[10px] font-semibold uppercase tracking-wider text-white/40">纬度</th>
              <th class="px-2.5 py-1.5 text-left text-[10px] font-semibold uppercase tracking-wider text-white/40">经度</th>
              <th class="px-2.5 py-1.5 text-left text-[10px] font-semibold uppercase tracking-wider text-white/40">高度</th>
              <th v-if="isTaskRoute" class="px-2.5 py-1.5 text-left text-[10px] font-semibold uppercase tracking-wider text-white/40">动作</th>
              <th v-if="isTaskRoute" class="px-2.5 py-1.5 text-left text-[10px] font-semibold uppercase tracking-wider text-white/40">停留</th>
              <th v-if="isTaskRoute" class="px-2.5 py-1.5 text-left text-[10px] font-semibold uppercase tracking-wider text-white/40">航速</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="wp in waypointsData" :key="wp.key" class="border-t border-white/[0.04] hover:bg-white/[0.03] transition-colors">
              <td class="px-2.5 py-1.5 text-white/50 font-mono">{{ wp.seq }}</td>
              <td class="px-2.5 py-1.5 text-white/60 font-mono text-[10px]">{{ wp.lat }}</td>
              <td class="px-2.5 py-1.5 text-white/60 font-mono text-[10px]">{{ wp.lon }}</td>
              <td class="px-2.5 py-1.5 text-white/50">{{ wp.alt }}</td>
              <td v-if="isTaskRoute" class="px-1 py-1">
                <n-select :value="wp.action" :options="waypointActionOptions" size="tiny"
                  @update:value="(val: WaypointAction) => emit('updateWaypointAction', wp.seq, val)" />
              </td>
              <td v-if="isTaskRoute" class="px-1 py-1">
                <n-input :value="String(wp.hold_time_s)" size="tiny" :disabled="wp.action !== 'hold'" placeholder="0"
                  @update:value="(val: string) => emit('updateWaypointHoldTime', wp.seq, val)" />
              </td>
              <td v-if="isTaskRoute" class="px-1 py-1">
                <n-input :value="wp.speed_m_s === '--' ? '' : wp.speed_m_s" size="tiny" placeholder="--"
                  @update:value="(val: string) => emit('updateWaypointSpeed', wp.seq, val)" />
              </td>
            </tr>
            <tr v-if="waypointsData.length === 0">
              <td :colspan="isTaskRoute ? 7 : 4" class="px-2.5 py-8 text-center text-white/20">暂无航点数据</td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  </div>
</template>

<style scoped>
/* 滚动条样式 */
:deep(.overflow-auto::-webkit-scrollbar) {
  width: 4px;
  height: 4px;
}
:deep(.overflow-auto::-webkit-scrollbar-track) {
  background: transparent;
}
:deep(.overflow-auto::-webkit-scrollbar-thumb) {
  background: rgba(255, 255, 255, 0.12);
  border-radius: 2px;
}
</style>
