import test from 'node:test'
import assert from 'node:assert/strict'
import { decodeNavigationTelemetry } from '../src/utils/navigationTelemetry.ts'
test('normalized MQTT degrees and meters must not be converted again',()=>{
  assert.deepEqual(decodeNavigationTelemetry({hdg:178.4,relative_alt:2.5,alt:32.5}),{heading:178.4,relative_alt:2.5,alt_msl:32.5})
})
test('zero altitude and north are valid; unknown heading is not',()=>{
  assert.equal(decodeNavigationTelemetry({hdg:0,relative_alt:0}).heading,0)
  assert.equal(decodeNavigationTelemetry({hdg:0,relative_alt:0}).relative_alt,0)
  for(const hdg of [null,655.35,65535,-1,NaN,Infinity]) assert.equal(decodeNavigationTelemetry({hdg}).heading,null)
})
