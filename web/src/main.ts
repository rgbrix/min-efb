import * as maplibregl from "maplibre-gl";
import type { StyleSpecification, LayerSpecification } from "maplibre-gl";
import type { FeatureCollection } from "geojson";
import "maplibre-gl/dist/maplibre-gl.css";
import { Protocol } from "pmtiles";
import workerUrl from "maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url";
import { layers as pmLayers, namedFlavor } from "@protomaps/basemaps";
import { KIND_COLOR, DASHED, altitudeFilter, flagsText, esc } from "./airspace";
import { loadCore, type CoreHandle, type Hit } from "./core";
import { initGate } from "./gate";
import "./style.css";

const BASE = import.meta.env.BASE_URL; // "/min-efb/"
const DATA = `${BASE}data/`;
const BASEMAP_URL = new URL(`${DATA}basemap.pmtiles`, location.href).href;
const VIEW_KEY = "efb-view";
const MAX_AGE_DAYS = 28;
const GPS_STALE_MS = 10_000;

maplibregl.setWorkerUrl(workerUrl);

const protocol = new Protocol();
maplibregl.addProtocol("pmtiles", protocol.tile);

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

async function hasBasemap(): Promise<boolean> {
  try {
    const r = await fetch(BASEMAP_URL, { headers: { Range: "bytes=0-6" } });
    if (!r.ok) return false;
    // Tjek PMTiles-signaturen, så en 404-side eller index.html ikke forveksles med et kort
    const head = new TextDecoder().decode((await r.arrayBuffer()).slice(0, 7));
    return head === "PMTiles";
  } catch {
    return false;
  }
}

function baseStyle(vector: boolean): StyleSpecification {
  if (vector) {
    return {
      version: 8,
      // Skrifttyper og ikoner ligger i appen selv (hentes i CI), så kortet virker offline.
      glyphs: new URL(`${BASE}fonts/{fontstack}/{range}.pbf`, location.href).href.replace(/%7B/g, "{").replace(/%7D/g, "}"),
      sprite: new URL(`${BASE}sprites/v4/light`, location.href).href,
      sources: {
        protomaps: {
          type: "vector",
          url: `pmtiles://${BASEMAP_URL}`,
          attribution: '© <a href="https://openstreetmap.org/copyright">OpenStreetMap</a> · <a href="https://protomaps.com">Protomaps</a> · <a href="https://www.openaip.net">openAIP</a>',
        },
      },
      layers: pmLayers("protomaps", namedFlavor("light"), { lang: "da" }) as LayerSpecification[],
    };
  }
  // Reserve: OSM-rasterfliser online (bruges kun, hvis grundkortpakken mangler)
  return {
    version: 8,
    glyphs: new URL(`${BASE}fonts/{fontstack}/{range}.pbf`, location.href).href.replace(/%7B/g, "{").replace(/%7D/g, "}"),
    sources: {
      osm: {
        type: "raster",
        tiles: ["https://tile.openstreetmap.org/{z}/{x}/{y}.png"],
        tileSize: 256,
        maxzoom: 18,
        attribution: '© <a href="https://openstreetmap.org/copyright">OpenStreetMap</a> · <a href="https://www.openaip.net">openAIP</a>',
      },
    },
    layers: [{ id: "osm", type: "raster", source: "osm", paint: { "raster-saturation": -0.6, "raster-opacity": 0.8 } }],
  };
}

function savedView(): { center: [number, number]; zoom: number } {
  try {
    const v = JSON.parse(localStorage.getItem(VIEW_KEY) || "");
    if (Array.isArray(v.center) && typeof v.zoom === "number") return v;
  } catch { /* første gang */ }
  return { center: [5.47, 51.0], zoom: 8 }; // EBZW
}

const LABEL_FONT = ["Noto Sans Medium"];

function addAeroLayers(map: maplibregl.Map, airspaces: FeatureCollection) {
  map.addSource("airspaces", { type: "geojson", data: airspaces });
  map.addSource("airports", { type: "geojson", data: `${DATA}airports.geojson` });
  map.addSource("rpp", { type: "geojson", data: `${DATA}reporting_points.geojson` });

  map.addLayer({
    id: "airspace-fill", type: "fill", source: "airspaces",
    paint: { "fill-color": KIND_COLOR, "fill-opacity": ["case", ["==", ["get", "typeCode"], 4], 0.14, 0.06] },
  });
  map.addLayer({
    id: "airspace-line", type: "line", source: "airspaces",
    paint: { "line-color": KIND_COLOR, "line-width": ["interpolate", ["linear"], ["zoom"], 6, 1, 11, 2.5] },
    filter: ["!", DASHED],
  });
  map.addLayer({
    id: "airspace-line-dash", type: "line", source: "airspaces",
    paint: { "line-color": KIND_COLOR, "line-width": ["interpolate", ["linear"], ["zoom"], 6, 1, 11, 2.5], "line-dasharray": [3, 2] },
    filter: DASHED,
  });
  map.addLayer({
    id: "airspace-label", type: "symbol", source: "airspaces", minzoom: 8,
    layout: {
      "symbol-placement": "line",
      "text-field": ["concat", ["get", "name"], "  ", ["get", "lower"], "–", ["get", "upper"]],
      "text-font": LABEL_FONT, "text-size": 11, "symbol-spacing": 350, "text-offset": [0, 0.8],
    },
    paint: { "text-color": KIND_COLOR, "text-halo-color": "#ffffff", "text-halo-width": 1.5 },
  });

  map.addLayer({
    id: "rpp", type: "circle", source: "rpp", minzoom: 7,
    paint: {
      "circle-radius": 4, "circle-color": ["case", ["get", "compulsory"], "#1f5fbf", "#ffffff"],
      "circle-stroke-color": "#1f5fbf", "circle-stroke-width": 1.5,
    },
  });
  map.addLayer({
    id: "rpp-label", type: "symbol", source: "rpp", minzoom: 9,
    layout: { "text-field": ["get", "name"], "text-font": LABEL_FONT, "text-size": 10, "text-offset": [0, 1.1], "text-anchor": "top" },
    paint: { "text-color": "#1f5fbf", "text-halo-color": "#ffffff", "text-halo-width": 1.2 },
  });

  map.addLayer({
    id: "airport", type: "circle", source: "airports",
    paint: {
      "circle-radius": ["interpolate", ["linear"], ["zoom"], 6, 3, 11, 7],
      "circle-color": "#ffffff", "circle-stroke-color": "#16201b", "circle-stroke-width": 2,
    },
  });
  map.addLayer({
    id: "airport-label", type: "symbol", source: "airports", minzoom: 7,
    layout: {
      "text-field": ["coalesce", ["get", "icao"], ["get", "name"]],
      "text-font": LABEL_FONT, "text-size": 11, "text-offset": [0, 1.1], "text-anchor": "top",
    },
    paint: { "text-color": "#16201b", "text-halo-color": "#ffffff", "text-halo-width": 1.5 },
  });
}

const AIRSPACE_LAYERS = ["airspace-fill", "airspace-line", "airspace-line-dash", "airspace-label"];
const GROUPS: Record<string, string[]> = {
  airspace: AIRSPACE_LAYERS,
  airport: ["airport", "airport-label"],
  rpp: ["rpp", "rpp-label"],
};

function applyAltitude(map: maplibregl.Map) {
  const alt = Number(($("alt") as HTMLInputElement).value);
  const all = ($("allAlt") as HTMLInputElement).checked;
  $("altOut").textContent = all ? "alle" : `${alt} ft`;
  for (const id of AIRSPACE_LAYERS) {
    const base = id === "airspace-line" ? ["!", DASHED] : id === "airspace-line-dash" ? DASHED : null;
    const f = altitudeFilter(alt, all);
    map.setFilter(id, (base ? ["all", base, f] : f) as maplibregl.FilterSpecification);
  }
}

const BADGE: Record<string, [string, string]> = {
  Inside: ["INDE", "in"],
  Possible: ["MULIG", "maybe"],
  Outside: ["UDENFOR", "out"],
};

function hitLine(h: Hit): string {
  const [label, cls] = h.horizontal ? BADGE[h.vertical] : ["VED SIDEN AF", "out"];
  const fl = flagsText(h.flags);
  const klass = h.cls ? ` · klasse ${esc(h.cls)}` : "";
  return `<div class="as"><span class="badge ${cls}">${label}</span> <b>${esc(h.name)}</b><br><span>${esc(h.kind)}${klass}</span><br><span class="lim">${esc(h.lower)} – ${esc(h.upper)}</span>${fl ? `<br><span class="flag">${esc(fl)}</span>` : ""}</div>`;
}

function popupFor(map: maplibregl.Map, core: CoreHandle | null, e: maplibregl.MapMouseEvent) {
  const R = 16; // finger, ikke musemarkør
  const box: [maplibregl.PointLike, maplibregl.PointLike] = [[e.point.x - R, e.point.y - R], [e.point.x + R, e.point.y + R]];
  const apt = map.queryRenderedFeatures(box, { layers: ["airport"] })[0];
  let html = "";
  if (apt) {
    const p = apt.properties as Record<string, unknown>;
    let freqs: { name: string; value: string; primary: boolean }[] = [];
    try { freqs = typeof p.freqs === "string" ? JSON.parse(p.freqs) : (p.freqs as typeof freqs) ?? []; } catch { /* */ }
    html += `<div class="apt"><b>${esc(p.icao)} ${esc(p.name)}</b><br><span>Elevation ${esc(p.elevFt)} ft</span>`;
    if (freqs.length) html += `<ul>${freqs.map((f) => `<li>${esc(f.name)} <b>${esc(f.value)}</b></li>`).join("")}</ul>`;
    html += "</div>";
  }
  const alt = Number(($("alt") as HTMLInputElement).value);
  if (core) {
    const hits = core.query(e.lngLat.lng, e.lngLat.lat, alt).filter((h) => h.horizontal);
    if (hits.length) {
      html += `<div class="hd">Luftrum her ved ${alt} ft AMSL (kernen v${esc(core.version)})</div>` + hits.map(hitLine).join("");
    } else if (!apt) {
      html += `<div class="hd">Intet luftrum i data her</div>`;
    }
  } else {
    html += `<div class="hd bad">Kernen er ikke indlæst – luftrum kan ikke vurderes</div>`;
  }
  if (!html) return;
  new maplibregl.Popup({ maxWidth: "340px" }).setLngLat(e.lngLat).setHTML(html).addTo(map);
}

interface Golden { version: string; total: number; verified: number; ok: number; failed: number;
  rows: { id: string; description: string; alt_ft: number; airspace: string; kind?: string; proposed?: string | null; core_answer: string; expected: string | null; result: string }[] }

// Samlet status: alle problemer samles her, og farven beregnes ud fra dem alle.
// Intet kan "rydde" en rød status, så længe problemet findes.
type Level = "bad" | "warn";
const issues = new Map<string, { level: Level; text: string }>();
function setIssue(key: string, level: Level | null, text = "") {
  if (level) issues.set(key, { level, text });
  else issues.delete(key);
  const all = [...issues.values()];
  const bad = all.filter((i) => i.level === "bad");
  $("status").classList.toggle("bad", bad.length > 0);
  $("status").classList.toggle("warn", bad.length === 0 && all.length > 0);
  const banner = $("banner");
  banner.hidden = bad.length === 0;
  banner.textContent = bad.length ? `BRUG IKKE APPEN: ${bad.map((i) => i.text).join(" · ")}` : "";
  $("issues").textContent = all.length ? all.map((i) => `${i.level === "bad" ? "FEJL" : "Bemærk"}: ${i.text}`).join(" · ") : "";
}

async function showGolden(core: CoreHandle | null) {
  const el = $("coreStatus");
  if (!core) {
    el.textContent = "Kerne: FEJL";
    setIssue("core", "bad", "kernen er ikke indlæst – luftrum kan ikke vurderes");
    return;
  }
  try {
    const g: Golden = await (await fetch(`${DATA}golden.json`, { cache: "no-cache" })).json();
    el.textContent = g.failed > 0
      ? `Kerne v${core.version}: ${g.failed} golden tests FEJLER`
      : `Kerne v${core.version}: ${g.verified}/${g.total} punkter bekræftet mod eAIP`;
    if (g.failed > 0) setIssue("golden", "bad", `${g.failed} golden tests fejler`);
    else if (g.verified < g.total) setIssue("golden", "warn", `${g.total - g.verified} golden-punkter ikke bekræftet mod eAIP`);
    $("goldenTable").innerHTML = `<tr><th>ID</th><th>Punkt</th><th>Kernen</th><th>eAIP</th><th></th></tr>` +
      g.rows.map((r) => `<tr><td>${esc(r.id)}</td><td>${esc(r.description)}<br><small>${esc(r.airspace)} ${esc(r.kind ?? "")} · ${esc(r.alt_ft)} ft</small></td><td>${esc(r.core_answer)}</td><td>${esc(r.expected ?? `– (forslag: ${r.proposed ?? "?"})`)}</td><td>${esc(r.result)}</td></tr>`).join("");
  } catch {
    el.textContent = `Kerne v${core.version}: ingen golden-rapport`;
    setIssue("golden", "warn", "ingen golden-rapport");
  }
}

async function showDataAge(core: CoreHandle | null, featureCount: number) {
  const el = $("dataAge");
  try {
    const meta = await (await fetch(`${DATA}meta.json`, { cache: "no-cache" })).json();
    const t = new Date(meta.fetchedAt);
    if (Number.isNaN(t.getTime())) throw new Error("fetchedAt");
    const days = Math.floor((Date.now() - t.getTime()) / 86400000);
    el.textContent = `openAIP-data hentet ${t.toLocaleDateString("da-DK")} (${days} d) · ${meta.counts.airspaces} luftrum · ${meta.countries.join(" + ")} · supplement, ikke primær navigation`;
    if (days > MAX_AGE_DAYS) setIssue("age", "bad", `data er ${days} dage gamle`);
    if (featureCount !== meta.counts.airspaces) setIssue("count", "bad", `kortet har ${featureCount} luftrum, datapakken siger ${meta.counts.airspaces}`);
    if (core && core.count + core.skipped !== featureCount) setIssue("corecount", "bad", `kernen kender ${core.count + core.skipped} af ${featureCount} luftrum`);
    if (core && core.skipped > 0) setIssue("skipped", "bad", `kernen sprang ${core.skipped} luftrum over`);
    const dropped = Object.values(meta.dropped ?? {}).reduce((n: number, d) => n + ((d as { noGeometry: number }).noGeometry ?? 0) + ((d as { badGeometry: number }).badGeometry ?? 0), 0);
    if (dropped > 0) setIssue("dropped", "warn", `${dropped} luftrum udeladt pga. fejl i kilden (se Om)`);
    if (meta.limitFlags > 0) setIssue("limits", "warn", `${meta.limitFlags} luftrum med manglende/ukendte grænser – vist som hele søjlen`);
    $("metaInfo").textContent = `Datapakke: ${meta.fetchedAt} · pr. land ${JSON.stringify(meta.countsByCountry ?? {})} · udeladt ${JSON.stringify(meta.dropped ?? {})} · kilder ${JSON.stringify(meta.sources)}`;
  } catch {
    el.textContent = "Ingen gyldige luftfartsdata";
    setIssue("meta", "bad", "ingen gyldig datapakke (meta.json)");
  }
  if (featureCount === 0) setIssue("data", "bad", "ingen luftrumsdata");
}

function initGps(map: maplibregl.Map) {
  const geo = new maplibregl.GeolocateControl({
    positionOptions: { enableHighAccuracy: true },
    trackUserLocation: true,
  });
  map.addControl(geo, "bottom-right");
  let lastFix = 0;
  setInterval(() => {
    const stale = !$("gps").hidden && Date.now() - lastFix > GPS_STALE_MS;
    $("gps").classList.toggle("stale", stale);
    $("gpsAge").hidden = !stale;
    if (stale) $("gpsAge").textContent = `GPS ${Math.round((Date.now() - lastFix) / 1000)} s gammel`;
  }, 1000);
  geo.on("geolocate", (pos: maplibregl.GeolocatePositionEvent) => {
    lastFix = pos.timestamp || Date.now();
    $("gps").hidden = false;
    const c = pos.coords;
    $("gsV").textContent = c.speed != null ? String(Math.round(c.speed * 1.943844)) : "–";
    $("trkV").textContent = c.heading != null && !Number.isNaN(c.heading) ? String(Math.round(c.heading)).padStart(3, "0") : "–";
    $("altV").textContent = c.altitude != null ? String(Math.round(c.altitude * 3.28084)) : "–";
  });
  geo.on("trackuserlocationend", () => { $("gps").hidden = true; });
  geo.on("error", () => { $("gps").hidden = false; lastFix = 0; });
}

let wakeLock: WakeLockSentinel | null = null;
async function toggleWake() {
  const btn = $("btnWake");
  if (wakeLock) {
    await wakeLock.release();
    wakeLock = null;
    btn.classList.remove("on");
    return;
  }
  try {
    wakeLock = await navigator.wakeLock.request("screen");
    btn.classList.add("on");
    wakeLock.addEventListener("release", () => { if (document.visibilityState === "visible") return; btn.classList.remove("on"); });
  } catch {
    alert("Skærmen kan ikke holdes tændt i denne browser.");
  }
}
document.addEventListener("visibilitychange", async () => {
  if (document.visibilityState === "visible" && $("btnWake").classList.contains("on")) {
    try { wakeLock = await navigator.wakeLock.request("screen"); } catch { /* */ }
  }
});

async function downloadBasemap() {
  const btn = $("btnOffline") as HTMLButtonElement;
  if (!(await hasBasemap())) { alert("Der er ingen grundkortpakke i denne udgave."); return; }
  btn.disabled = true;
  try {
    const r = await fetch(BASEMAP_URL, { cache: "reload" });
    if (!r.ok || !r.body) throw new Error(String(r.status));
    const total = Number(r.headers.get("content-length")) || 0;
    const reader = r.body.getReader();
    const chunks: Uint8Array[] = [];
    let got = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      chunks.push(value);
      got += value.length;
      btn.textContent = total ? `${Math.round((got / total) * 100)} %` : `${Math.round(got / 1e6)} MB`;
    }
    const blob = new Blob(chunks as BlobPart[], { type: "application/octet-stream" });
    const cache = await caches.open("basemap");
    await cache.put(BASEMAP_URL, new Response(blob, { headers: { "Content-Type": "application/octet-stream", "Content-Length": String(blob.size) } }));
    btn.textContent = "Offline ✓";
    localStorage.setItem("efb-offline", new Date().toISOString());
  } catch (e) {
    btn.textContent = "Offline-kort";
    alert(`Kunne ikke hente grundkortet (${e}).`);
  } finally {
    btn.disabled = false;
  }
}

async function start() {
  const [vector, asText] = await Promise.all([
    hasBasemap(),
    fetch(`${DATA}airspaces.geojson`).then((r) => (r.ok ? r.text() : Promise.reject(r.status))).catch(() => ""),
  ]);
  const airspaces: FeatureCollection = asText ? JSON.parse(asText) : { type: "FeatureCollection", features: [] };
  let core: CoreHandle | null = null;
  try {
    core = asText ? await loadCore(asText) : null;
  } catch (err) {
    console.error("aerocore", err);
  }
  if (!asText) setIssue("data", "bad", "luftrumsdata kunne ikke hentes");
  const view = savedView();
  const map = new maplibregl.Map({
    container: "map",
    style: baseStyle(vector),
    center: view.center,
    zoom: view.zoom,
    maxZoom: 13,
    attributionControl: { compact: true },
  });
  map.addControl(new maplibregl.NavigationControl({ visualizePitch: false }), "bottom-right");
  map.addControl(new maplibregl.ScaleControl({ unit: "nautical" }), "bottom-left");
  initGps(map);

  map.on("load", () => {
    addAeroLayers(map, airspaces);
    applyAltitude(map);
  });
  map.on("moveend", () => {
    const c = map.getCenter();
    localStorage.setItem(VIEW_KEY, JSON.stringify({ center: [c.lng, c.lat], zoom: map.getZoom() }));
  });
  map.on("click", (e) => popupFor(map, core, e));

  $("alt").addEventListener("input", () => applyAltitude(map));
  $("allAlt").addEventListener("change", () => applyAltitude(map));
  $("btnLayers").addEventListener("click", () => { $("layers").hidden = !$("layers").hidden; });
  $("btnAbout").addEventListener("click", () => ($("about") as HTMLDialogElement).showModal());
  $("btnWake").addEventListener("click", toggleWake);
  $("btnOffline").addEventListener("click", downloadBasemap);
  // Vis kun "Offline ✓", hvis grundkortet faktisk ligger i cachen (iOS kan have ryddet den).
  caches.open("basemap").then((c) => c.match(BASEMAP_URL)).then((r) => {
    $("btnOffline").textContent = r ? "Offline ✓" : "Offline-kort";
    if (!r && localStorage.getItem("efb-offline")) {
      localStorage.removeItem("efb-offline");
      setIssue("offline", "warn", "offline-grundkortet er slettet af enheden – hent det igen");
    }
  }).catch(() => { /* ingen Cache API */ });

  document.querySelectorAll<HTMLInputElement>("#layers input[data-layer]").forEach((cb) => {
    cb.addEventListener("change", () => {
      for (const id of GROUPS[cb.dataset.layer!]) map.setLayoutProperty(id, "visibility", cb.checked ? "visible" : "none");
    });
  });
  document.querySelectorAll<HTMLButtonElement>("#layers button[data-goto]").forEach((b) => {
    b.addEventListener("click", () => {
      map.flyTo(b.dataset.goto === "dk" ? { center: [10.0, 56.2], zoom: 7 } : { center: [5.47, 51.0], zoom: 8.5 });
      $("layers").hidden = true;
    });
  });

  showDataAge(core, airspaces.features.length);
  showGolden(core);
}

initGate().then(start);
