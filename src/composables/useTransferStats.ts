import { onBeforeUnmount } from 'vue'
export function createTransferStats(stats:{received:number;elapsed:number;rate:number},now=()=>performance.now()) {
  let started:number | null=null
  function reset() {started=null;stats.received=0;stats.elapsed=0;stats.rate=0}
  function start() {reset();started=now()}
  function update(count=stats.received) {
    if(started===null) return
    stats.received=count;stats.elapsed=Math.max(0,(now()-started)/1000)
    stats.rate=stats.elapsed>0 ? count/stats.elapsed : 0
  }
  function stop(count=stats.received) {update(count);started=null}
  return {reset,start,update,stop}
}
export function useTransferStats(stats:{received:number;elapsed:number;rate:number}) {
  const tracker=createTransferStats(stats)
  let timer:ReturnType<typeof setInterval> | undefined
  function stop(count?:number) {clearInterval(timer);timer=undefined;tracker.stop(count)}
  function reset() {stop();tracker.reset()}
  function start() {reset();tracker.start();timer=setInterval(()=>tracker.update(),100)}
  onBeforeUnmount(()=>stop())
  return {...tracker,start,stop,reset}
}
