import test from 'node:test'
import assert from 'node:assert/strict'
test('repeated unknown messages produce one batched storage write',async(t)=>{
  let writes=0
  globalThis.window={localStorage:{getItem:()=>null,setItem:()=>writes++},addEventListener:()=>{}}
  t.mock.timers.enable({apis:['setTimeout']})
  try {
    const m=await import('../src/composables/useUnknownMessages.ts')
    for(let i=0;i<200;i++)m.collectUnknownMessage(`Custom sensor value ${i}`)
    assert.equal(writes,0)
    t.mock.timers.tick(2000)
    assert.equal(writes,1)
    assert.equal(m.unknownMessages.value[0].count,200)
  }finally{delete globalThis.window;t.mock.timers.reset()}
})
