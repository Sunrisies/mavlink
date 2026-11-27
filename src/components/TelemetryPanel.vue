<script setup lang="ts">
import { computed } from "vue"
import type { Telemetry } from "../types"

const props = defineProps<{
  telemetry: Telemetry
}>()

const telemetryType: Record<string, string> = {
  MANUAL: "手动", HOLD: "停船", AUTO: "自动", GUIDE: "指点",
  RTL: "返航", LOITER: "留待"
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
  <div class="grid grid-cols-4 gap-1.5">
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">横滚</span>
      <span class="text-[13px] font-semibold text-white/90 font-mono">{{ telemetry.roll_deg ?? "--" }}°</span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">俯仰</span>
      <span class="text-[13px] font-semibold text-white/90 font-mono">{{ telemetry.pitch_deg ?? "--" }}°</span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">偏航</span>
      <span class="text-[13px] font-semibold text-white/90 font-mono">{{ telemetry.yaw_deg ?? "--" }}°</span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">航向</span>
      <span title="GLOBAL_POSITION_INT 航向，单位：度" class="text-[13px] font-semibold text-white/90 font-mono">{{ telemetry.heading !== null ? `${Math.round(telemetry.heading) % 360}°` : '--' }}</span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">地速</span>
      <span class="text-[13px] font-semibold text-white/90 font-mono">{{ telemetry.groundspeed?.toFixed(1) ?? "--" }}</span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">相对高度 · m</span>
      <span title="GLOBAL_POSITION_INT 相对 Home 高度，单位：米" class="text-[13px] font-semibold text-white/90 font-mono">{{ telemetry.relative_alt !== null && Number.isFinite(telemetry.relative_alt) ? (Math.abs(telemetry.relative_alt) < 0.05 ? '0.0' : telemetry.relative_alt.toFixed(1)) : '--' }}</span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">电池</span>
      <span class="text-[13px] font-semibold text-white/90 font-mono">{{ telemetry.voltage ? (telemetry.voltage / 1000).toFixed(1) : "--" }}V</span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">电量</span>
      <span class="text-[13px] font-semibold font-mono" :class="(telemetry.battery_remaining ?? 0) > 30 ? 'text-green-400' : 'text-red-400'">
        {{ telemetry.battery_remaining ?? "--" }}%
      </span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">GPS</span>
      <span class="text-[11px] font-semibold text-white/90">{{ fixTypeText }}</span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">精度</span>
      <span class="text-[13px] font-semibold text-white/90 font-mono">{{ telemetry.eph !== null ? (telemetry.eph / 100).toFixed(1) : "---" }}m</span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">卫星</span>
      <span class="text-[13px] font-semibold text-white/90 font-mono">{{ telemetry.satellites ?? 0 }}</span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">状态</span>
      <span class="text-[13px] font-semibold font-mono" :class="telemetry.armed ? 'text-green-400' : 'text-orange-400'">
        {{ telemetry.armed ? "已解锁" : "已锁定" }}
      </span>
    </div>
    <div class="flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">模式</span>
      <span class="text-[13px] font-semibold text-blue-300 font-mono">{{ telemetryType[telemetry.mode] ?? telemetry.mode }}</span>
    </div>
    <div class="col-span-3 flex flex-col justify-center px-2 py-1.5 rounded-lg bg-white/[0.04] border border-white/[0.06]">
      <span class="text-[10px] text-white/40 uppercase tracking-wider">位置</span>
      <span class="text-[11px] font-semibold text-white/60 font-mono">
        {{ telemetry.lat ? (telemetry.lat / 1e7).toFixed(6) : "--" }},
        {{ telemetry.lon ? (telemetry.lon / 1e7).toFixed(6) : "--" }}
      </span>
    </div>
  </div>
</template>
