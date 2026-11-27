// Rust MQTT payload already converts GLOBAL_POSITION_INT to degrees and meters.
// VFR_HUD/AHRS2 altitude is not relative altitude and must not overwrite it.
export function decodeNavigationTelemetry(data: Record<string, unknown>) {
  const finite=(v:unknown)=>typeof v==='number' && Number.isFinite(v) ? v : null
  const heading=finite(data.hdg)
  return {
    heading:heading!==null && heading>=0 && heading<360 ? heading : null,
    relative_alt:finite(data.relative_alt),
    alt_msl:finite(data.alt),
  }
}
