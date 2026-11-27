import test from 'node:test'
import assert from 'node:assert/strict'
import {createOperationFeedback} from '../src/composables/useOperationFeedback.ts'
test('request does not report success until a matching completion arrives',()=>{
  const notices=[]; const f=createOperationFeedback((text,kind)=>notices.push({text,kind}))
  f.start({type:'set_list'})
  assert.equal(notices.at(-1).kind,'info')
  f.receive({resource:'fence',type:'upload_complete'})
  assert.equal(notices.length,1)
  f.receive({type:'upload_complete'})
  assert.equal(notices.at(-1).kind,'success');f.dispose()
})
test('readback, rejected commands, duplicates, and passive telemetry',()=>{
  const notices=[]; const failed=[]
  const f=createOperationFeedback((text,kind)=>notices.push({text,kind}),(...args)=>failed.push(args))
  f.start({resource:'fence',type:'set_home'})
  f.receive({resource:'fence',type:'home_position',confirmed:false})
  assert.equal(notices.length,1)
  f.receive({resource:'fence',type:'home_position',confirmed:true})
  assert.equal(notices.at(-1).kind,'success')
  assert.equal(f.start({type:'arm',arm:true}),true)
  assert.equal(f.start({type:'arm',arm:true}),false)
  f.receive({resource:'control',type:'operation_result',operation:'arm',success:false,error:'DENIED'})
  assert.equal(notices.at(-1).kind,'error');assert.equal(failed.length,1);f.dispose()
})
