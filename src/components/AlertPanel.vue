<script setup lang="ts">
import type { FlightAlert } from '../composables/useAlerts'
import { severityLabels } from '../composables/useAlerts'
import { computed } from 'vue'
import { translateFlightMessage } from '../utils/flightMessages'
import { unknownMessages, exportUnknownMessages } from '../composables/useUnknownMessages'
const props=defineProps<{alerts:FlightAlert[];expanded:boolean;unread:number;showAll:boolean}>()
const rows=computed(()=>props.alerts.map(alert=>({...alert,translation:translateFlightMessage(alert.text)})))
const emit=defineEmits<{toggle:[];clear:[];read:[];'update:showAll':[value:boolean]}>()
</script>
<template>
  <section class="alert-panel rounded-xl border border-white/[0.08] bg-white/[0.04] flex-shrink-0 overflow-hidden">
    <button class="alert-heading" :aria-expanded="expanded" aria-controls="flight-alert-list" @click="emit('toggle')">
      <span class="flex items-center gap-2"><span :class="unread ? 'text-amber-400' : 'text-white/50'" aria-hidden="true">⚠</span>故障告警<span v-if="unread" class="unread-badge">{{ unread }} 未读</span></span>
      <span class="text-white/45 text-[11px]">{{ expanded ? '收起 −' : '展开 +' }}</span>
    </button>
    <div v-show="expanded" id="flight-alert-list">
      <div class="flex flex-wrap items-center gap-2 px-3 pb-2 text-[11px] text-white/60">
        <label class="flex items-center gap-1.5 cursor-pointer mr-auto"><input type="checkbox" :checked="showAll" @change="emit('update:showAll',($event.target as HTMLInputElement).checked)">包含提示信息</label>
        <button class="alert-action" @click="emit('read')">全部已读</button>
        <button class="alert-action" @click="emit('clear')">清空记录</button>
      </div>
      <div class="alert-list" aria-live="polite" aria-relevant="additions">
        <p v-if="!alerts.length" class="p-4 text-center text-xs text-white/45">暂无{{ showAll ? '飞控消息' : '故障告警' }}<br><span class="text-[10px]">显示本次页面连接期间收到的消息</span></p>
        <article v-for="alert in rows" :key="alert.id" class="alert-row" :class="{'critical':alert.severity<=3}">
          <div class="flex items-center gap-2 text-[10px] mb-1">
            <span class="severity" :class="alert.severity<=3 ? 'text-red-300 bg-red-500/15' : alert.severity===4 ? 'text-amber-300 bg-amber-500/15' : 'text-sky-300 bg-sky-500/15'">{{ severityLabels[alert.severity] }}</span>
            <time class="text-white/45">{{ new Date(alert.time).toLocaleTimeString('zh-CN') }}</time>
            <span v-if="alert.count>1" class="ml-auto text-white/50">×{{ alert.count }}</span>
          </div>
          <p class="text-xs leading-relaxed text-white/85 break-words whitespace-pre-wrap">{{ alert.translation.text }}</p>
          <details v-if="alert.translation.translated" class="text-[10px] text-white/45 mt-1">
            <summary class="cursor-pointer hover:text-white/80">查看原文</summary>
            <p class="mt-1 break-words whitespace-pre-wrap">{{ alert.text }}</p>
          </details>
          <span v-else class="text-[10px] text-white/35">原文 · 暂无中文译文</span>
        </article>
      </div>
      <div class="px-3 py-2 text-[10px] text-white/45 border-t border-white/5 flex items-center justify-between gap-2">
        <span>未匹配模板 {{ unknownMessages.length }} 条</span>
        <button class="alert-action" :disabled="!unknownMessages.length" @click="exportUnknownMessages">导出未翻译消息</button>
      </div>
      <p class="px-3 pb-2 text-[10px] text-white/35">未匹配消息仅保存在本机；已读或清空不会解除飞控故障。</p>
    </div>
  </section>
</template>
<style scoped>
.alert-panel {color:#e2e8f0}
.alert-heading {display:flex;width:100%;align-items:center;justify-content:space-between;padding:11px 12px;font-size:12px;font-weight:600;gap:8px}
.alert-heading:hover,.alert-action:hover {background:#ffffff08;color:white}
.unread-badge {font-size:10px;border-radius:5px;background:#f59e0b20;color:#fcd34d;padding:2px 6px}
.alert-list {max-height:min(240px,30vh);overflow:auto;scrollbar-width:thin}
.alert-row {margin:0 10px 6px;padding:8px 10px;border-radius:6px;background:#ffffff04;border-left:2px solid #eab30880}
.alert-row.critical {border-left-color:#f87171}
.severity {padding:1px 5px;border-radius:4px}
.alert-action {padding:3px 5px;border-radius:4px}
button:focus-visible,input:focus-visible {outline:2px solid #34d399;outline-offset:2px}
</style>
