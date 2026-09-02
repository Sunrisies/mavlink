<script setup lang="ts">
import { computed } from "vue"
import type { Telemetry } from "../types"

const props = defineProps<{
  telemetry: Telemetry
}>()

const telemetryType: Record<string, string> = {
  MANUAL: "手动",
  HOLD: "停船",
  AUTO: "自动",
  GUIDE: "指点",
  RTL: "返航",
  LOITER: "留待"
}

const fixTypeText = computed(() => {
  const fixMap: Record<number, string> = {
    0: "无GPS", 1: "无定位", 2: "2D定位", 3: "3D定位",
    4: "GPS+惯导", 5: "RTK浮动", 6: "RTK固定"
  }
  return props.telemetry.fix_type !== null
    ? fixMap[props.telemetry.fix_type] || `类型${props.telemetry.fix_type}`
    : "无定位"
})
</script>

<template>
  <div class="telemetry-grid">
    <div class="tel-cell">
      <span class="tel-label">横滚</span>
      <span class="tel-value">{{ telemetry.roll_deg ?? "--" }}°</span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">俯仰</span>
      <span class="tel-value">{{ telemetry.pitch_deg ?? "--" }}°</span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">偏航</span>
      <span class="tel-value">{{ telemetry.yaw_deg ?? "--" }}°</span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">航向</span>
      <span class="tel-value">{{ telemetry.heading?.toFixed(0) ?? "--" }}°</span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">地速</span>
      <span class="tel-value">{{ telemetry.groundspeed?.toFixed(1) ?? "--" }}</span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">高度</span>
      <span class="tel-value">{{ telemetry.relative_alt ? (telemetry.relative_alt / 1000).toFixed(1) : "--" }}</span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">电池</span>
      <span class="tel-value">{{ telemetry.voltage ? (telemetry.voltage / 1000).toFixed(1) : "--" }}V</span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">电量</span>
      <span class="tel-value" :class="{ 'text-green-400': (telemetry.battery_remaining ?? 0) > 30, 'text-red-400': (telemetry.battery_remaining ?? 0) <= 30 }">
        {{ telemetry.battery_remaining ?? "--" }}%
      </span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">GPS</span>
      <span class="tel-value text-xs">{{ fixTypeText }}</span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">精度</span>
      <span class="tel-value">{{ telemetry.eph !== null ? (telemetry.eph / 100).toFixed(1) : "---" }}m</span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">卫星</span>
      <span class="tel-value">{{ telemetry.satellites ?? 0 }}</span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">状态</span>
      <span class="tel-value" :class="telemetry.armed ? 'text-green-400' : 'text-orange-400'">
        {{ telemetry.armed ? "已解锁" : "已锁定" }}
      </span>
    </div>
    <div class="tel-cell">
      <span class="tel-label">模式</span>
      <span class="tel-value text-blue-300">{{ telemetryType[telemetry.mode] ?? telemetry.mode }}</span>
    </div>
    <div class="tel-cell col-span-2">
      <span class="tel-label">位置</span>
      <span class="tel-value font-mono text-xs">
        {{ telemetry.lat ? (telemetry.lat / 1e7).toFixed(6) : "--" }},
        {{ telemetry.lon ? (telemetry.lon / 1e7).toFixed(6) : "--" }}
      </span>
    </div>
  </div>
</template>

<style scoped>
.telemetry-grid {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: 6px;
}

.tel-cell {
  display: flex;
  flex-direction: column;
  justify-content: center;
  padding: 6px 10px;
  border-radius: 8px;
  background: rgba(255, 255, 255, 0.04);
  border: 1px solid rgba(255, 255, 255, 0.06);
  min-height: 44px;
}

.tel-label {
  font-size: 10px;
  text-transform: uppercase;
  letter-spacing: 0.8px;
  color: rgba(255, 255, 255, 0.4);
  margin-bottom: 2px;
}

.tel-value {
  font-size: 14px;
  font-weight: 600;
  color: rgba(255, 255, 255, 0.9);
  font-family: "SF Mono", "Cascadia Code", "Fira Code", ui-monospace, monospace;
}

.col-span-2 {
  grid-column: span 2;
}
</style>
