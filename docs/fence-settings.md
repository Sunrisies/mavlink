# 围栏动作与 Home

命令复用 `thing/product/{boat_id}/commands`，携带 `resource: "fence"`。
回复复用 `waypoints/upload`，同样携带 resource。不增加 topic。

| type | 请求字段 | 成功回复 |
|---|---|---|
| get_action | 无 | action_complete, action |
| set_action | action: 0..4 | 参数写入、读取验证后 action_complete |
| get_home | 无 | home_position, lat, lon, alt, confirmed=true |
| set_home | lat, lon, alt | COMMAND_ACK 接受并回读匹配后 home_position |
| get_status | 无 | fence_status |

action 是 Rover 的 FENCE_ACTION：0 仅报告，1 RTL/HOLD，2 HOLD，3 SmartRTL/RTL/HOLD，4 SmartRTL/HOLD。
Home 是飞控全局返航位置，不是 Plane 专用的围栏返回点；alt 为海拔米。
Home 设置使用 COMMAND_INT 整数经纬度，避免 COMMAND_LONG 浮点坐标精度损失。
飞控拒绝、回读不匹配及超时均返回 upload_error。
fence_status 包括 breached、breach_count、breach_type、breach_time_ms（最近越界的飞控启动毫秒数）。
被动状态消息 confirmed=false，不结束正在进行的其他操作。

检查：Rust 全功能检查、前端类型检查/构建、6 项围栏测试通过。
实机设置动作与 Home、实际越界行为尚需重启程序后联调。
