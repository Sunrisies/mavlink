export type RouteType = "route" | "task"
export type WaypointAction = "none" | "manual" | "hold" | "rtl"

export interface Waypoint {
  seq: number
  lat: number
  lon: number
  alt: number
  action: WaypointAction
  hold_time_s: number
  speed_m_s: number | null
}

export interface Telemetry {
  roll_deg: string | null
  pitch_deg: string | null
  yaw_deg: string | null
  groundspeed: number | null
  airspeed: number | null
  heading: number | null
  climb: number | null
  lat: number | null
  lon: number | null
  relative_alt: number | null
  alt_msl: number | null
  voltage: number | null
  current: number | null
  battery_remaining: number | null
  consumed: number | null
  fix_type: number | null
  satellites: number | null
  eph: number | null
  armed: boolean
  mode: string
  ekf_flags: number | null
  mission_seq: number
  mission_total: number
  current_cmd: string
  vib: { x: number; y: number; z: number }
  temperature: number | null
  press_abs: number | null
  load: number | null
}

export interface MissionUpload {
  active: boolean
  total: number
  requested: Set<number>
  status: string
}

export interface WaypointStats {
  elapsed: number
  received: number
  rate: number
  status: string
}
