type Notify=(text:string,kind:'info'|'success'|'warning'|'error',duration?:number)=>void
const labels:Record<string,string>={get_list:'读取航线',set_list:'写入航线',clear_list:'清除航线',arm:'加锁/解锁',set_mode:'切换模式',goto:'指点航行',get_action:'读取越界动作',set_action:'保存越界动作',get_home:'读取 Home',set_home:'设置 Home',get_status:'读取越界状态',enable_fence:'围栏启停',get_status_device:'查询设备状态'}
export function createOperationFeedback(notify:Notify,onFailure:(resource:string,operation:string,error:string)=>void=()=>{}) {
  const pending=new Map<string,{operation:string;resource:string;label:string;requestId:string;timer:ReturnType<typeof setTimeout>;expire:()=>void}>()
  const key=(resource:string,operation:string)=>`${resource}:${operation}`
  function remove(k:string) {const v=pending.get(k);if(v)clearTimeout(v.timer);pending.delete(k);return v}
  function start(command:any) {
    const resource=command.resource || (['arm','set_mode','goto'].includes(command.type)?'control':'mission')
    const operation=command.type,k=key(resource,operation)
    if(pending.has(k)) {notify('当前操作正在等待飞控确认，请勿重复发送','warning');return false}
    const requestId=globalThis.crypto?.randomUUID?.() || `${Date.now().toString(36)}-${Array.from(globalThis.crypto?.getRandomValues?.(new Uint8Array(16)) || Array.from({length:16},()=>Math.floor(Math.random()*256)),v=>v.toString(16).padStart(2,'0')).join('')}`
    command.request_id=requestId
    let label=operation==='cancel_operation' ? '取消任务传输' : labels[operation] || operation
    if(resource==='fence') label=label.replace('航线','围栏')
    if(operation==='arm')label=command.arm?'解锁':'加锁'
    const expire=()=>{
      remove(k);const error='等待设备确认超时，结果未知，请检查连接或回读确认'
      notify(`${label}：${error}`,'error',8000);onFailure(resource,operation,error)
    }
    const timer=setTimeout(expire,60000)
    pending.set(k,{operation,resource,label,requestId,timer,expire});notify(`${label}：请求已发送，等待设备确认…`,'info');return true
  }
  function receive(msg:any) {
    if(msg.request_id && ![...pending.values()].some(v=>v.requestId===msg.request_id)) return false
    const resource=msg.resource || 'mission'
    if(msg.type==='waypoint' || msg.type==='waypoint_download_start' || msg.type==='upload_progress' || (typeof msg.seq==='number' && !msg.type)) {
      const op=msg.type==='waypoint'||msg.type==='waypoint_download_start' ? 'get_list':'set_list'
      const entry=pending.get(key(resource,op))
      if(entry){clearTimeout(entry.timer);entry.timer=setTimeout(entry.expire,60000)}
      return
    }
    let operation=msg.operation as string | undefined
    const outcomes:Record<string,string>={waypoints_complete:'get_list',upload_complete:'set_list',clear_complete:'clear_list',enable_complete:'enable_fence',action_complete:'get_action',home_position:'get_home',fence_status:'get_status'}
    if(!operation) operation=outcomes[msg.type]
    if((msg.type==='home_position'||msg.type==='fence_status') && !msg.confirmed)return
    if(msg.type==='action_complete' && pending.has(key(resource,'set_action')))operation='set_action'
    if(msg.type==='home_position' && pending.has(key(resource,'set_home')))operation='set_home'
    const failure=msg.type==='upload_error'||msg.type==='operation_error'||(msg.type==='operation_result' && !msg.success)
    if(failure && !operation) {
      const match=[...pending.values()].find(v=>v.resource===resource)
      operation=match?.operation
    }
    if(!operation)return
    const current=pending.get(key(resource,operation))
    if(current && msg.request_id && current.requestId!==msg.request_id)return
    const entry=remove(key(resource,operation));if(!entry)return
    if(failure) {
      const error=msg.error||'飞控拒绝执行，请查看告警面板'
      notify(`${entry.label}失败：${error}`,'error',8000);onFailure(resource,operation,error)
    } else {
      const count=msg.type==='waypoints_complete' ? `（${msg.count ?? msg.waypoints?.length ?? msg.data?.length ?? 0} 项）` : ''
      notify(`${entry.label}完成${count}`,'success',5000)
    }
  }
  function cancel(command:any,error:string,kind:'error'|'info'='error') {
    const entry=[...pending.values()].find(v=>v.operation===command.type && v.resource===(command.resource || (['arm','set_mode','goto'].includes(command.type)?'control':'mission')))
    if(entry){remove(key(entry.resource,entry.operation));notify(`${entry.label}${kind==='error'?'失败':'已取消'}：${error}`,kind,8000);onFailure(entry.resource,entry.operation,error)}
  }
  function dispose(){for(const v of pending.values())clearTimeout(v.timer);pending.clear()}
  return {start,receive,cancel,dispose}
}
