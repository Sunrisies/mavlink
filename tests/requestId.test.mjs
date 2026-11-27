import test from 'node:test'
import assert from 'node:assert/strict'
import {createOperationFeedback} from '../src/composables/useOperationFeedback.ts'
test('late completion cannot finish the next request or update the UI',()=>{
  const notices=[];const f=createOperationFeedback((text,kind)=>notices.push({text,kind}))
  const old={type:'set_list'};f.start(old)
  f.cancel(old,'first expired')
  const current={type:'set_list'};f.start(current)
  assert.notEqual(old.request_id,current.request_id)
  assert.equal(f.receive({type:'upload_complete',request_id:old.request_id}),false)
  assert.equal(notices.at(-1).kind,'info')
  f.receive({type:'upload_complete',request_id:current.request_id})
  assert.equal(notices.at(-1).kind,'success')
  assert.equal(f.receive({type:'upload_complete',request_id:current.request_id}),false)
  f.dispose()
})
test('HTTP deployments without crypto.randomUUID can still issue requests',()=>{
  const descriptor=Object.getOwnPropertyDescriptor(globalThis,'crypto')
  const f=createOperationFeedback(()=>{})
  try {
    Object.defineProperty(globalThis,'crypto',{configurable:true,value:{getRandomValues:(buffer)=>buffer.fill(3)}})
    const command={type:'get_list'}
    assert.equal(f.start(command),true)
    assert.ok(command.request_id.length>20 && command.request_id.length<=80)
  }finally{f.dispose();Object.defineProperty(globalThis,'crypto',descriptor)}
})
