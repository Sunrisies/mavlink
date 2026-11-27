import test from 'node:test'
import assert from 'node:assert/strict'
import {createTransferStats} from '../src/composables/useTransferStats.ts'
test('counts unique received items and freezes elapsed and rate at completion',()=>{
  let now=1000
  const stats={received:99,elapsed:0,rate:0}
  const tracker=createTransferStats(stats,()=>now)
  tracker.start(); assert.equal(stats.received,0)
  now=3000;tracker.update(60);assert.equal(stats.elapsed,2);assert.equal(stats.rate,30)
  now=5000;tracker.stop(120);assert.equal(stats.elapsed,4);assert.equal(stats.rate,30)
  now=9000;tracker.update();assert.equal(stats.elapsed,4)
  tracker.reset();assert.deepEqual(stats,{received:0,elapsed:0,rate:0})
})
test('empty download has finite rate even with zero elapsed',()=>{
  const stats={received:0,elapsed:0,rate:0}
  const tracker=createTransferStats(stats,()=>0)
  tracker.start();tracker.stop(0);assert.equal(stats.rate,0)
})
