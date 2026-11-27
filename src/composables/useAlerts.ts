import { computed, ref } from 'vue'
import { collectUnknownMessage } from './useUnknownMessages.ts'

export interface FlightAlert {
  id:number; time:number; severity:number; text:string; count:number; unread:boolean
}
const names = ['EMERGENCY','ALERT','CRITICAL','ERROR','WARNING','NOTICE','INFO','DEBUG']
export const severityLabels = ['紧急','警报','严重','错误','警告','提示','信息','调试']
function severityValue(value:unknown):number {
  if (typeof value==='number') return value
  const text=typeof value==='string' ? value : JSON.stringify(value ?? '')
  return names.findIndex(name=>text.includes(`MAV_SEVERITY_${name}`) || text===name)
}
export function useAlerts() {
  const alerts=ref<FlightAlert[]>([])
  const expanded=ref(false)
  const showAll=ref(false)
  let nextId=0
  const fragments=new Map<string,{text:string;next:number;time:number;alertId:number}>()
  const unread=computed(()=>alerts.value.filter(v=>v.unread && v.severity<=4).length)
  const visible=computed(()=>alerts.value.filter(v=>showAll.value || v.severity<=4))
  function markRead() { alerts.value.forEach(v=>{v.unread=false}) }
  function toggle() { expanded.value=!expanded.value; if(expanded.value) markRead() }
  function clear() { alerts.value=[]; fragments.clear() }
  function receive(event:any) {
    if(event.message_type!=='STATUSTEXT') return
    const raw=event.data?.STATUSTEXT ?? event.data
    if (!raw) return
    const severity=severityValue(raw.severity)
    if(!Number.isInteger(severity) || severity<0 || severity>7) return
    const text=typeof raw.text==='string' ? raw.text.replace(/\0.*$/s,'') : Array.isArray(raw.text) ? new TextDecoder().decode(new Uint8Array(raw.text)).replace(/\0.*$/s,'') : ''
    if(!text.trim()) return
    const now=Date.now()
    for(const [key,v] of fragments) if(now-v.time>10000) fragments.delete(key)
    const key=`${event.header?.system_id}:${event.header?.component_id}:${raw.id}`
    const chunk=Number(raw.chunk_seq || 0)
    if(raw.id && chunk>0) {
      const previous=fragments.get(key)
      if(!previous || previous.next!==chunk) return
      previous.text+=text; previous.next++; previous.time=now
      const alert=alerts.value.find(v=>v.id===previous.alertId)
      if(alert) alert.text=previous.text
      if(raw.complete) { fragments.delete(key); collectUnknownMessage(previous.text) }
      return
    }
    if(!raw.id || raw.complete) collectUnknownMessage(text)
    const last=alerts.value[0]
    let alert:FlightAlert
    if(last && last.severity===severity && last.text===text && now-last.time<10000) {
      last.count++; last.time=now; last.unread=!expanded.value; alert=last
    } else {
      alert={id:++nextId,time:now,severity,text,count:1,unread:!expanded.value}
      alerts.value.unshift(alert); alerts.value.length=Math.min(alerts.value.length,200)
    }
    if(raw.id && !raw.complete) {
      if(fragments.size>=32) fragments.delete(fragments.keys().next().value!)
      fragments.set(key,{text,next:1,time:now,alertId:alert.id})
    }
  }
  return { alerts,expanded,showAll,unread,visible,receive,toggle,clear,markRead }
}
