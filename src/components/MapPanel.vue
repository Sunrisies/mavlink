<script setup lang="ts">
import { onMounted, watch } from "vue"
import * as L from "leaflet"
import type { LatLngExpression } from "leaflet"
import type { Waypoint, WaypointAction } from "../types"

const props = defineProps<{
  waypoints: Map<number, Waypoint>
  isTaskRoute: boolean
}>()

const emit = defineEmits<{
  addWaypoint: [lat: number, lon: number]
}>()

let map: L.Map | null = null
let waypointsLayer: L.LayerGroup | null = null
let polylineLayer: L.Polyline | null = null

const actionColorMap: Record<WaypointAction, string> = {
  none: "#ff7800",
  hold: "#3b82f6",
  manual: "#eab308",
  rtl: "#ef4444"
}

const actionLabelMap: Record<WaypointAction, string> = {
  none: "无动作",
  manual: "手动接管",
  hold: "停留等待",
  rtl: "返航结束"
}

type TMapType = "vec" | "cva" | "img" | "cia" | "ter" | "cta" | "ibo" | "eva" | "eia"

function addTMap(layer: TMapType) {
  const cvaLayer = L.tileLayer(
    `http://t0.tianditu.gov.cn/DataServer?T=${layer}_w&x={x}&y={y}&l={z}&tk=6460c0045a3ab09f33e9f40c2d1d36a4`,
    { noWrap: true }
  )
  return cvaLayer.addTo(map!)
}

onMounted(() => {
  map = L.map("leaf_map", {
    center: [30.5217, 114.3948],
    zoom: 13,
    minZoom: 1,
    maxZoom: 21,
    maxBounds: L.latLngBounds(L.latLng(-180, -180), L.latLng(180, 180))
  })

  addTMap("img")
  addTMap("cva")
  L.control.scale().addTo(map)

  map.on("click", (e: L.LeafletMouseEvent) => {
    emit("addWaypoint", e.latlng.lat, e.latlng.lng)
  })
})

watch(
  () => [props.waypoints, props.isTaskRoute],
  () => {
    renderWaypointsOnMap()
  },
  { deep: true }
)

function renderWaypointsOnMap() {
  if (!map) return

  if (waypointsLayer) {
    waypointsLayer.clearLayers()
  } else {
    waypointsLayer = L.layerGroup().addTo(map)
  }
  polylineLayer = null

  const waypoints = Array.from(props.waypoints.values())
    .sort((a, b) => a.seq - b.seq)

  waypoints.forEach((wp) => {
    const color = actionColorMap[wp.action] || "#ff7800"

    const circleMarker = L.circleMarker([wp.lat, wp.lon], {
      radius: 5,
      fillColor: color,
      color: "#000",
      weight: 1,
      opacity: 1,
      fillOpacity: 0.8
    }).addTo(waypointsLayer!)

    const actionText = wp.action !== "none"
      ? `<br>动作: ${actionLabelMap[wp.action]}`
        + (wp.action === "hold" ? `<br>停留: ${wp.hold_time_s}s` : "")
        + (wp.speed_m_s !== null ? `<br>航速: ${wp.speed_m_s}m/s` : "")
      : ""

    circleMarker.bindPopup(`
      <div>
        <strong>航点 ${wp.seq}</strong><br>
        纬度: ${wp.lat.toFixed(6)}<br>
        经度: ${wp.lon.toFixed(6)}<br>
        高度: ${wp.alt.toFixed(2)} m${actionText}
      </div>
    `)
  })

  if (waypoints.length >= 2) {
    const coordinates = waypoints.map((wp) => [wp.lat, wp.lon]) as LatLngExpression[]
    polylineLayer = L.polyline(coordinates, {
      color: props.isTaskRoute ? "#3b82f6" : "red"
    }).addTo(waypointsLayer!)
    map.fitBounds(polylineLayer.getBounds(), { padding: [30, 30] })
  } else if (waypoints.length === 1) {
    map.setView([waypoints[0].lat, waypoints[0].lon], Math.max(map.getZoom(), 13))
  }
}

defineExpose({ renderWaypointsOnMap })
</script>

<template>
  <div id="leaf_map" class="h-full w-full"></div>
</template>
