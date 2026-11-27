<script setup lang="ts">
import { ref, computed, onBeforeUnmount } from "vue"
export interface FenceVertex { lat: number; lon: number }
export interface FencePolygon { shape: "polygon"; rule: "inclusion" | "exclusion"; vertices: FenceVertex[] }
const emit = defineEmits<{
  command: [command: Record<string, unknown>]
  change: [polygons: FencePolygon[]]
  drawing: [active: boolean]
  home: [home: {lat:number;lon:number;alt:number}]
}>()
const polygons = ref<FencePolygon[]>([])
const drawing = ref(false)
const busy = ref(false)
const status = ref("")
const rule = ref<"inclusion" | "exclusion">("inclusion")
const draft = ref<FenceVertex[]>([])
const action = ref<number | null>(null)
const homeLat = ref<number | null>(null)
const homeLon = ref<number | null>(null)
const homeAlt = ref<number | null>(null)
const breach = ref<{breached:boolean;breach_count:number;breach_type:string;breach_time_ms:number} | null>(null)
const breachUpdated = ref("")
const actionOptions = [
  {label:'0 · 仅报告',value:0}, {label:'1 · RTL 返航，失败则停止',value:1},
  {label:'2 · HOLD 停止',value:2}, {label:'3 · SmartRTL → RTL → 停止',value:3}, {label:'4 · SmartRTL → 停止',value:4}
]
function setHome() {
  if (homeLat.value===null || homeLon.value===null || homeAlt.value===null) {status.value='请填写 Home 经纬度及海拔高度';return}
  send('set_home',{lat:homeLat.value,lon:homeLon.value,alt:homeAlt.value})
}
const visible = computed(() => [...polygons.value, ...(draft.value.length ? [{ shape: "polygon" as const, rule: rule.value, vertices: draft.value }] : [])])
let timer: ReturnType<typeof setTimeout> | undefined
onBeforeUnmount(() => clearTimeout(timer))
function update() { emit("change", visible.value) }
function draw() {
  drawing.value = !drawing.value
  emit("drawing", drawing.value)
}
function addVertex(lat: number, lon: number) {
  if (drawing.value && !busy.value) { draft.value.push({ lat, lon }); update() }
}
function finish() {
  if (draft.value.length < 3) { status.value = "至少需要三个顶点"; return }
  polygons.value.push({ shape:"polygon", rule:rule.value, vertices:[...draft.value] })
  draft.value = []; drawing.value = false; emit("drawing", false); update()
}
function send(type: string, extra: Record<string, unknown> = {}) {
  if (busy.value) return
  if (type === "set_list" && (!polygons.value.length || draft.value.length)) { status.value="请先完成围栏绘制"; return }
  busy.value=true; status.value="等待飞控确认…"
  emit("command", { type, resource:"fence", ...extra })
  timer=setTimeout(() => { busy.value=false; status.value="操作超时，请检查连接后重试" }, 20000)
}
function receive(msg: any) {
  if (msg.resource !== "fence") return
  if (msg.type === 'fence_enabled') return
  if (msg.type === 'fence_status') {
    breach.value=msg
    breachUpdated.value=new Date().toLocaleTimeString('zh-CN')
    if (!msg.confirmed) return
    clearTimeout(timer); busy.value=false; status.value='已读取飞控越界状态'; return
  }
  if (msg.type === 'home_position') {
    homeLat.value=msg.lat; homeLon.value=msg.lon; homeAlt.value=msg.alt
    emit('home',{lat:msg.lat,lon:msg.lon,alt:msg.alt})
    if (!msg.confirmed) return
    clearTimeout(timer); busy.value=false; status.value='Home 已回读确认'; return
  }
  if (msg.type === "upload_progress") { status.value=`围栏发送进度 ${msg.seq+1}/${msg.total}`; return }
  clearTimeout(timer); busy.value=false
  if (msg.type === 'action_complete') {
    action.value=msg.action; status.value=`越界动作已确认：${actionOptions.find(v=>v.value===msg.action)?.label || msg.action}`
  } else if (msg.type === "waypoints_complete") {
    polygons.value=msg.data || []; draft.value=[]; update(); status.value=`已读取 ${polygons.value.length} 个围栏`
  } else if (msg.type === "upload_complete") {
    status.value="写入成功，正在回读验证"; send("get_list")
  } else if (msg.type === "clear_complete") {
    polygons.value=[]; draft.value=[]; update(); status.value="飞控围栏已清除"
  } else if (msg.type === "enable_complete") status.value=msg.enabled ? "已核对飞控实时状态：围栏已开启" : "已核对飞控实时状态：全部围栏已关闭"
  else if (msg.type === "upload_error") status.value=`操作失败：${msg.error}`
}
function clearLocal() { polygons.value=[]; draft.value=[]; update(); status.value="已清除网页绘制，未修改飞控" }
function pauseDrawing() { drawing.value=false; emit('drawing',false) }
defineExpose({ addVertex, receive, pauseDrawing })
</script>

<template>
  <section class="fence-panel rounded-xl bg-white/[0.04] border border-white/[0.06] p-3 flex-shrink-0">
    <div class="flex items-center justify-between gap-2 mb-2.5">
      <div class="flex items-center gap-2">
        <svg class="w-3.5 h-3.5 text-white/40" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
          <path stroke-width="1.7" stroke-linejoin="round" d="M12 3 3 7v6c0 4 5 7 9 9 4-2 9-5 9-9V7L12 3Z" />
          <path stroke-width="1.7" d="m8 12 3 3 5-6" />
        </svg>
        <h3 class="text-[11px] font-semibold tracking-wider text-white/50">电子围栏</h3>
      </div>
      <span class="text-[11px] text-white/50">{{ polygons.length }} 个区域 · {{ draft.length }} 个顶点</span>
    </div>
    <div class="flex items-center gap-2 mb-2.5">
      <span class="text-[11px] text-white/50 w-8">区域</span>
      <n-select v-model:value="rule" :disabled="drawing || busy" size="small" class="flex-1"
        :options="[{label:'允许区域 · 保持在区域内',value:'inclusion'},{label:'禁止区域 · 避开区域',value:'exclusion'}]" />
    </div>
    <div class="flex flex-wrap gap-1.5 mb-2">
      <n-button :disabled="busy" :type="drawing ? 'warning' : 'primary'" size="small" @click="draw">{{ drawing ? '暂停绘制' : '绘制' }}</n-button>
      <n-button :disabled="busy || draft.length < 3" type="success" size="small" @click="finish">完成区域</n-button>
      <n-button :disabled="busy || !draft.length" size="small" @click="draft.pop(); update()">撤销顶点</n-button>
      <n-button :disabled="busy || (!polygons.length && !draft.length)" size="small" @click="clearLocal">清除绘制</n-button>
    </div>
    <p class="text-[11px] leading-relaxed text-white/55 mb-3">{{ drawing ? '正在绘制：点击地图添加顶点，至少 3 点后完成区域。' : '先绘制区域，再写入飞控。写入后需单独启用。' }}</p>
    <div class="border-t border-white/[0.08] pt-2.5 space-y-2">
      <div class="flex flex-wrap gap-1.5">
        <n-button :disabled="busy" size="small" @click="send('get_list')">读取</n-button>
        <n-button :disabled="busy || !polygons.length || !!draft.length" type="success" size="small" @click="send('set_list', {data:polygons})">写入围栏</n-button>
        <n-button :disabled="busy" type="error" size="small" secondary @click="send('clear_list')">清除飞控围栏</n-button>
      </div>
    </div>
    <details class="fence-settings mt-3 border-t border-white/[0.08] pt-2">
      <summary class="cursor-pointer text-xs font-medium text-white/70 py-1.5">围栏设置 <span class="text-[11px] text-white/40 ml-1">启停 · 越界动作 · Home</span></summary>
      <div class="flex gap-1.5 mt-2">
        <n-button :disabled="busy" size="small" type="primary" secondary class="flex-1" @click="send('enable_fence', {enabled:true})">启用围栏</n-button>
        <n-button :disabled="busy" size="small" class="flex-1" @click="send('enable_fence', {enabled:false})">停用全部围栏</n-button>
      </div>
    <div class="border-t border-white/[0.08] mt-3 pt-2.5 space-y-2">
      <h4 class="text-[11px] font-semibold text-white/60">越界动作 · Rover</h4>
      <n-select v-model:value="action" :options="actionOptions" :disabled="busy" placeholder="先读取飞控当前动作" size="small" />
      <div class="flex gap-1.5">
        <n-button size="small" :disabled="busy" @click="send('get_action')">读取动作</n-button>
        <n-button size="small" type="primary" :disabled="busy || action===null" @click="send('set_action',{action})">保存动作</n-button>
      </div>
      <h4 class="text-[11px] font-semibold text-white/60 pt-1">Home 返航位置</h4>
      <p class="text-[11px] text-white/50">修改的是飞控全局 Home；高度为海拔米，不是相对高度。</p>
      <div class="grid grid-cols-2 gap-2">
        <label class="text-[11px] text-white/60">纬度<n-input-number v-model:value="homeLat" :disabled="busy" :min="-90" :max="90" :show-button="false" size="small" /></label>
        <label class="text-[11px] text-white/60">经度<n-input-number v-model:value="homeLon" :disabled="busy" :min="-180" :max="180" :show-button="false" size="small" /></label>
      </div>
      <label class="block text-[11px] text-white/60">海拔高度（m）<n-input-number v-model:value="homeAlt" :disabled="busy" :show-button="false" size="small" /></label>
      <div class="flex gap-1.5">
        <n-button size="small" :disabled="busy" @click="send('get_home')">读取 Home</n-button>
        <n-button size="small" type="primary" :disabled="busy || homeLat===null || homeLon===null || homeAlt===null" @click="setHome">设置 Home</n-button>
      </div>
    </div>
    </details>
    <div class="fence-status mt-3 border-t border-white/[0.08] pt-2.5 space-y-2">
      <div class="flex items-center justify-between gap-2 pt-1">
        <span class="text-[11px]" :class="breach?.breached ? 'text-red-400' : 'text-white/70'">{{ !breach ? '越界状态：未读取' : breach.breached ? '当前已越界' : '当前未越界' }}</span>
        <n-button size="tiny" :disabled="busy" @click="send('get_status')">刷新状态</n-button>
      </div>
      <p v-if="breach" class="text-[11px] text-white/55">累计 {{ breach.breach_count }} 次 · {{ breach.breach_type }}<br>更新时间：{{ breachUpdated }}<span v-if="breach.breach_count > 0"><br>最近越界：飞控启动后 {{ (breach.breach_time_ms/1000).toFixed(1) }} 秒</span></p>
    </div>
    <p v-if="status" role="status" class="mt-2.5 rounded-md bg-white/[0.04] px-2 py-1.5 text-[11px] leading-relaxed text-white/75 break-words">{{ status }}</p>
  </section>
</template>

<style scoped>
.fence-panel { color: #e2e8f0; }
</style>
