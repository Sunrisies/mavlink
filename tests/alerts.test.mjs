import test from 'node:test'
import assert from 'node:assert/strict'
import {useAlerts} from '../src/composables/useAlerts.ts'

const event=(text,severity=4,extra={})=>({message_type:'STATUSTEXT',header:{system_id:1,component_id:1},data:{text,severity,...extra}})
test('warning filtering, repeated messages, and unread state',()=>{
  const a=useAlerts()
  a.receive(event('GPS unhealthy'))
  a.receive(event('GPS unhealthy'))
  a.receive(event('Ready',6))
  assert.equal(a.visible.value.length,1)
  assert.equal(a.visible.value[0].count,2)
  assert.equal(a.unread.value,1)
  a.toggle(); assert.equal(a.unread.value,0)
  a.showAll.value=true; assert.equal(a.visible.value.length,2)
  a.clear(); assert.equal(a.alerts.value.length,0)
})
test('legacy enum and byte text decode correctly',()=>{
  const a=useAlerts()
  a.receive(event([69,75,70,0], 'MAV_SEVERITY_ERROR'))
  assert.equal(a.visible.value[0].text,'EKF')
  assert.equal(a.visible.value[0].severity,3)
  a.receive({message_type:'HEARTBEAT',data:{}})
  a.receive(event('invalid',99))
  assert.equal(a.alerts.value.length,1)
})
test('ordered chunks join, out-of-order chunks are ignored',()=>{
  const a=useAlerts()
  a.receive(event('PreArm: ',4,{id:12,chunk_seq:0,complete:false}))
  a.receive(event('missing',4,{id:12,chunk_seq:2,complete:true}))
  a.receive(event('GPS unhealthy',4,{id:12,chunk_seq:1,complete:true}))
  assert.equal(a.visible.value.length,1)
  assert.equal(a.visible.value[0].text,'PreArm: GPS unhealthy')
})
test('history stays bounded',()=>{
  const a=useAlerts()
  for(let i=0;i<220;i++) a.receive(event(`Warning ${i}`))
  assert.equal(a.alerts.value.length,200)
  assert.equal(a.alerts.value[0].text,'Warning 219')
})
