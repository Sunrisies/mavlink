// Source inventory: src/data/flight-message-inventory.json, ArduPilot 1511f271.
// Only explicit templates are translated; unknown text is never guessed.
const dictionary: Record<string,string> = {
  'EKF3 waiting for GPS config data':'EKF3 正在等待 GPS 配置数据',
  'AHRS: waiting for home':'AHRS：正在等待 Home 位置',
  '3D Accel calibration needed':'需要进行 3D Accel 校准',
  'Accels calibrated requires reboot':'Accel 校准完成，需要重启',
  'Accels inconsistent':'多个 Accel 数据不一致',
  'Accels not healthy':'Accel 状态异常',
  'Gyros inconsistent':'多个 Gyro 数据不一致',
  'Gyros not calibrated':'Gyro 尚未校准',
  'Gyros not healthy':'Gyro 状态异常',
  'Compass calibrated requires reboot':'Compass 校准完成，需要重启',
  'Compass calibration running':'Compass 正在校准',
  'Compass offsets too high':'Compass 偏移量过大',
  'Compasses inconsistent':'多个 Compass 数据不一致',
  'Compass %d not healthy':'Compass %d 状态异常',
  'Compass %d not calibrated':'Compass %d 尚未校准',
  'Compass not calibrated':'Compass 尚未校准',
  'GPS %d still configuring this GPS':'GPS %d 仍在配置中',
  'GPS %d: detected %s':'GPS %d：已检测到 %s',
  'GPS %d: was not found':'GPS %d：未找到',
  'GPS %i: Bad fix':'GPS %i：定位状态不佳',
  'GPS %i: not healthy':'GPS %i：状态异常',
  'GPS %i: primary but TYPE 0':'GPS %i：被设为主 GPS，但 TYPE 为 0',
  'GPS positions differ by %4.1fm':'GPS 位置相差 %4.1fm',
  'GPS and AHRS differ by %4.1fm':'GPS 与 AHRS 位置相差 %4.1fm',
  'GPS_AUTO_SWITCH==2 but no blending':'GPS_AUTO_SWITCH==2，但未进行融合',
  'GPS: RTCM parsing for chan %u':'GPS：正在解析通道 %u 的 RTCM 数据',
  'EKF3 IMU%u initialised':'EKF3 IMU%u 已初始化',
  'EKF3 IMU%u forced reset':'EKF3 IMU%u 被强制重置',
  'EKF3 IMU%u origin set':'EKF3 IMU%u 已设置原点',
  'EKF3 IMU%u tilt alignment complete':'EKF3 IMU%u 倾斜对准完成',
  'EKF3 IMU%u is using GPS':'EKF3 IMU%u 正在使用 GPS',
  'EKF3 IMU%u is using external nav data':'EKF3 IMU%u 正在使用外部导航数据',
  'EKF3 IMU%u is using range beacons':'EKF3 IMU%u 正在使用测距信标',
  'EKF3 IMU%u started relative aiding':'EKF3 IMU%u 已开始相对辅助定位',
  'EKF3 IMU%u stopped aiding':'EKF3 IMU%u 已停止辅助定位',
  'EKF3 IMU%u switching to compass %u':'EKF3 IMU%u 正在切换到 Compass %u',
  'EKF3 IMU%u GSF: not enough memory':'EKF3 IMU%u GSF：内存不足',
  'EKF3 IMU%uGSF: allocation failed':'EKF3 IMU%uGSF：内存分配失败',
  'EKF3 IMU%u initial pos NE = %3.1f,%3.1f (m)':'EKF3 IMU%u 初始位置 NE = %3.1f,%3.1f (m)',
  'EKF3 IMU%u initial pos NED = %3.1f,%3.1f,%3.1f (m)':'EKF3 IMU%u 初始位置 NED = %3.1f,%3.1f,%3.1f (m)',
  'EKF3 IMU%u initial vel NED = %3.1f,%3.1f,%3.1f (m/s)':'EKF3 IMU%u 初始速度 NED = %3.1f,%3.1f,%3.1f (m/s)',
  'EKF3 IMU%u initial beacon pos D offset = %3.1f (m)':'EKF3 IMU%u 初始信标位置 D 偏移 = %3.1f (m)',
  'EKF failsafe':'EKF 故障保护已触发',
  'Radio failsafe on':'Radio 故障保护已触发',
  '%s Failsafe Cleared':'%s 故障保护已解除',
  '%s Failsafe':'%s 故障保护已触发',
  'Failsafe - Continuing Auto Mode':'故障保护：继续执行 AUTO 模式',
  'No Mission. Can\'t set AUTO.':'没有航线任务，无法切换到 AUTO',
  'Need Position Estimate':'需要位置估计数据',
  'Mode requires mission':'此模式需要航线任务',
  'Mode not armable':'此模式不允许解锁',
  'Mode not rudder-armable':'此模式不允许通过舵杆解锁',
  'System not initialised':'系统尚未初始化',
  'Motors Emergency Stopped':'Motors 已紧急停止',
  'Hardware safety switch':'硬件安全开关未解除',
  'Disarm Switch on':'加锁开关处于开启状态',
  'Disarm: rudder disarm disabled':'加锁：舵杆加锁功能未启用',
  'Mission Complete':'任务已完成',
  'Reached waypoint #%u':'已到达航点 #%u',
  'Reached waypoint #%u. Loiter for %u seconds':'已到达航点 #%u，Loiter %u 秒',
  'Finished active loiter':'主动 Loiter 已完成',
  'Auto mission changed, restarted command':'AUTO 任务已变更，已重新执行指令',
  'Auto mission changed but failed to restart command':'AUTO 任务已变更，但重新执行指令失败',
  'Flight plan update rejected':'航线更新被拒绝',
  'Missing mission item: %s':'缺少任务项：%s',
  'Skipping invalid cmd #%i':'跳过无效指令 #%i',
  'Only %u items are supported':'最多支持 %u 个任务项',
  'Need mavlink2 for item transfer':'此任务项传输需要 MAVLink 2',
  'got MISSION_REQUEST; use MISSION_REQUEST_INT!':'收到 MISSION_REQUEST；应使用 MISSION_REQUEST_INT',
  'got MISSION_ITEM; GCS should send MISSION_ITEM_INT':'收到 MISSION_ITEM；GCS 应发送 MISSION_ITEM_INT',
  'Failed to open fence storage':'无法打开围栏存储',
  'Min Alt fence enabled (auto enable)':'最低高度围栏已自动启用',
  'Fence breach':'电子围栏越界',
  'FENCE_AUTOENABLE is %u, will be removed in 4.7, use 3':'FENCE_AUTOENABLE 为 %u，此选项将在 4.7 移除，请使用 3',
  'Logging failed':'日志记录失败',
  'Logging not started':'日志记录尚未开始',
  'Downloading logs':'正在下载日志',
  'No SD card':'未检测到 SD 卡',
  'Param storage failed':'参数存储失败',
  'parameter storage full':'参数存储已满',
  'CrashDump data detected':'检测到 CrashDump 数据',
  'IOMCU is unhealthy':'IOMCU 状态异常',
  'Main loop slow (%uHz < %uHz)':'主循环频率偏低（%uHz < %uHz）',
  'Board (%1.1fv) out of range %1.1f-%1.1fv':'Board 电压（%1.1fv）超出范围 %1.1f-%1.1fv',
  'Servo voltage to low (%1.2fv < %1.2fv)':'Servo 电压过低（%1.2fv < %1.2fv）',
  'heater temp low (%0.1f < %i)':'加热器温度偏低（%0.1f < %i）',
  'temperature cal running':'正在进行温度校准',
  'Batch sampling requires reboot':'批量采样配置需要重启',
  'RC calibrating':'RC 正在校准',
  'RC%d_MAX is less than RC%d_TRIM':'RC%d_MAX 小于 RC%d_TRIM',
  'RC%d_MIN is greater than RC%d_TRIM':'RC%d_MIN 大于 RC%d_TRIM',
  'SERVO%d_MAX is less than SERVO%d_TRIM':'SERVO%d_MAX 小于 SERVO%d_TRIM',
  'SERVO%d_MIN is greater than SERVO%d_TRIM':'SERVO%d_MIN 大于 SERVO%d_TRIM',
  'SERVO%u_FUNCTION=%u on disabled channel':'已停用通道上的 SERVO%u_FUNCTION=%u',
  'Mode channel and RC%d_OPTION conflict':'模式通道与 RC%d_OPTION 冲突',
  'Multiple SERIAL ports configured for RC input':'多个 SERIAL 端口被配置为 RC 输入',
  'Duplicate Aux Switch Options':'辅助开关选项重复',
  'Auxiliary authorisation refused':'辅助授权被拒绝',
  'Waiting for auxiliary authorisation':'正在等待辅助授权',
  'Too many auxiliary authorisers':'辅助授权器数量过多',
  'memory low for auxiliary authorisation':'辅助授权所需内存不足',
  'Warning: Arming Checks Disabled':'警告：解锁检查已关闭',
  'WP_SPEED too low':'WP_SPEED 过低',
  'Sailing enabled with no WindVane':'已启用 Sailing，但没有 WindVane',
  'terrain disabled':'Terrain 已停用',
  'terrain required but disabled':'需要 Terrain，但该功能已停用',
  'Terrain out of memory':'Terrain 内存不足',
  'ADSB out of memory':'ADSB 内存不足',
  'Failed to open %s':'无法打开 %s',
  'No mission library present':'未包含 Mission 库',
  'No rally library present':'未包含 Rally 库',
  'Can\'t check rally without position':'没有位置数据，无法检查 Rally',
  'No sufficiently close rally point located':'未找到足够近的 Rally 点',
  'Manual recovery started':'已开始手动恢复',
  'AUTO triggered off':'AUTO 触发已关闭',
  'Triggered AUTO with pin':'通过引脚触发 AUTO',
  'Triggered AUTO xaccel=%.1f':'已触发 AUTO，xaccel=%.1f',
  'Delaying %u sec':'等待 %u 秒',
  'speed: %.1f m/s':'速度：%.1f m/s',
}
const placeholder=/%(?:\d+\$)?[-+0 #]*\d*(?:\.\d+)?(?:ll|l|h)?[sudiufxX]/g
const escape=(s:string)=>s.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')
const rules=Object.entries(dictionary).map(([source,target])=>{
  let cursor=0,pattern='^'
  for(const m of source.matchAll(placeholder)) {
    pattern+=escape(source.slice(cursor,m.index))+(m[0].endsWith('s')?'(.+?)':'([-+]?\\d+(?:\\.\\d+)?(?:[eE][-+]?\\d+)?)')
    cursor=m.index!+m[0].length
  }
  return {pattern:new RegExp(pattern+escape(source.slice(cursor))+'$'),target}
})
export interface MessageTranslation { text:string; translated:boolean }
const cache=new Map<string,MessageTranslation>()
export function translateFlightMessage(original:string):MessageTranslation {
  const cached=cache.get(original); if(cached) return cached
  const source=original.trim()
  let result:MessageTranslation={text:original,translated:false}
  const prefix=/^(PreArm|Arm|AHRS|Baro|Airspeed|DroneCAN|Generator|Mount|VisOdom):\s*(.+)$/.exec(source)
  if(prefix) {
    const child=translateFlightMessage(prefix[2]!)
    if(child.translated) result={text:`${prefix[1]==='PreArm'?'解锁前检查':prefix[1]==='Arm'?'解锁检查':prefix[1]}：${child.text}`,translated:true}
  }
  if(!result.translated) for(const rule of rules) {
    const match=rule.pattern.exec(source)
    if(match) {let index=1;result={text:rule.target.replace(placeholder,()=>match[index++]!),translated:true};break}
  }
  if(cache.size>=500) cache.delete(cache.keys().next().value!)
  cache.set(original,result); return result
}
export const translationTemplateCount=Object.keys(dictionary).length
