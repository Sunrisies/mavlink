<script setup lang="ts">
import { ref } from "vue"

defineProps<{
  disabled: boolean
}>()

const emit = defineEmits<{
  arm: []
  disarm: []
  setMode: [mode: string]
}>()

const flightModeOptions = [
  { label: "手动模式", value: "MANUAL" },
  { label: "定高模式", value: "ALT_HOLD" },
  { label: "悬停模式", value: "HOLD" },
  { label: "自动模式", value: "AUTO" },
  { label: "返航模式", value: "RTL" },
  { label: "降落模式", value: "LAND" },
  { label: "特技模式", value: "ACRO" },
  { label: "位置保持", value: "POSHOLD" },
  { label: "跟随模式", value: "FOLLOW" }
]

const selectedMode = ref("MANUAL")
</script>

<template>
  <div class="section-block">
    <div class="section-header">
      <svg class="w-3.5 h-3.5 opacity-50" fill="none" stroke="currentColor" viewBox="0 0 24 24">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.066 2.573c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.573 1.066c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.066-2.573c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z"/>
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 12a3 3 0 11-6 0 3 3 0 016 0z"/>
      </svg>
      <span>飞控控制</span>
    </div>

    <div class="flex gap-2 mb-3">
      <n-button @click="emit('arm')" type="primary" size="small" :disabled="disabled" class="flex-1">
        解锁
      </n-button>
      <n-button @click="emit('disarm')" type="error" size="small" :disabled="disabled" class="flex-1">
        加锁
      </n-button>
    </div>

    <div class="flex gap-2 items-center">
      <n-select
        v-model:value="selectedMode"
        :options="flightModeOptions"
        size="small"
        class="flex-1"
      />
      <n-button @click="emit('setMode', selectedMode)" type="primary" size="small" :disabled="disabled">
        切换
      </n-button>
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
</style>
