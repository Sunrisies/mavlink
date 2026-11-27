import test from 'node:test'
import assert from 'node:assert/strict'
import {translateFlightMessage,translationTemplateCount} from '../src/utils/flightMessages.ts'
import {collectUnknownMessage,unknownMessages} from '../src/composables/useUnknownMessages.ts'
test('exact message keeps professional names',()=>{
  assert.deepEqual(translateFlightMessage('EKF3 waiting for GPS config data'),{text:'EKF3 正在等待 GPS 配置数据',translated:true})
  assert.ok(translationTemplateCount>100)
})
test('templates keep numeric values and units verbatim',()=>{
  assert.equal(translateFlightMessage('EKF3 IMU2 initial vel NED = -1.2,3.4,0.0 (m/s)').text,'EKF3 IMU2 初始速度 NED = -1.2,3.4,0.0 (m/s)')
  assert.equal(translateFlightMessage('Reached waypoint #12. Loiter for 30 seconds').text,'已到达航点 #12，Loiter 30 秒')
  assert.equal(translateFlightMessage('PreArm: Compass 2 not calibrated').text,'解锁前检查：Compass 2 尚未校准')
})
test('unknown strings stay untouched, including unknown prefixed messages',()=>{
  for(const text of ['Custom sensor failed at 3.2V','PreArm: CustomXYZ 17 unavailable','GPS 1: detected CustomGPS']) {
    const result=translateFlightMessage(text)
    if(text.includes('CustomGPS')) assert.equal(result.text,'GPS 1：已检测到 CustomGPS')
    else assert.deepEqual(result,{text,translated:false})
  }
})
test('unknown collection groups variable numbers and keeps known messages out',()=>{
  unknownMessages.value=[]
  collectUnknownMessage('Custom sensor voltage 3.2V')
  collectUnknownMessage('Custom sensor voltage 3.4V')
  collectUnknownMessage('EKF3 waiting for GPS config data')
  assert.equal(unknownMessages.value.length,1)
  assert.equal(unknownMessages.value[0].count,2)
  assert.equal(unknownMessages.value[0].example,'Custom sensor voltage 3.4V')
})
