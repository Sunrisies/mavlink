import { ref } from 'vue'
import { translateFlightMessage } from '../utils/flightMessages.ts'
interface UnknownMessage { template:string; example:string; count:number; lastSeen:number }
const key='mavlink-untranslated-v1'
function restore():UnknownMessage[] {
  if(typeof window==='undefined') return []
  try {
    const value=JSON.parse(window.localStorage.getItem(key) || '[]')
    return Array.isArray(value) ? value.filter(v=>typeof v.template==='string' && typeof v.example==='string' && typeof v.count==='number' && typeof v.lastSeen==='number').slice(0,300) : []
  } catch {return []}
}
export const unknownMessages=ref<UnknownMessage[]>(restore())
let saveTimer:ReturnType<typeof setTimeout> | undefined
export function flushUnknownMessages() {
  clearTimeout(saveTimer);saveTimer=undefined
  try {if(typeof window!=='undefined') window.localStorage.setItem(key,JSON.stringify(unknownMessages.value))} catch { /* Session collection still works without storage. */ }
}
if(typeof window!=='undefined')window.addEventListener('pagehide',flushUnknownMessages)
export function collectUnknownMessage(text:string) {
  if(translateFlightMessage(text).translated || !text.trim() || text.length>2048) return
  const template=text.replace(/(?<![A-Za-z0-9_])[-+]?\d+(?:\.\d+)?(?:[eE][-+]?\d+)?/g,'{n}')
  const existing=unknownMessages.value.find(v=>v.template===template)
  if(existing) {existing.count++;existing.lastSeen=Date.now();existing.example=text}
  else {unknownMessages.value.unshift({template,example:text,count:1,lastSeen:Date.now()});unknownMessages.value.length=Math.min(300,unknownMessages.value.length)}
  if(typeof window!=='undefined' && !saveTimer)saveTimer=setTimeout(flushUnknownMessages,2000)
}
export function exportUnknownMessages() {
  const blob=new Blob([JSON.stringify({exportedAt:new Date().toISOString(),messages:unknownMessages.value},null,2)],{type:'application/json'})
  const url=URL.createObjectURL(blob),link=document.createElement('a')
  link.href=url;link.download='flight-messages-untranslated.json';link.click()
  setTimeout(()=>URL.revokeObjectURL(url),1000)
}
