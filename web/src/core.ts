/**
 * Indpakning af aerocore (Rust → WASM). Web-koden regner aldrig selv på luftrum – den spørger kernen.
 * `core-pkg/` bygges af CI med wasm-bindgen og ligger ikke i git.
 */
import init, { AeroCore } from "./core-pkg/aerocore.js";

export type VStatus = "Inside" | "Possible" | "Outside";

export interface Hit {
  id: string;
  name: string;
  kind: string;
  cls: string;
  lower: string;
  upper: string;
  flags: string[];
  horizontal: boolean;
  distance_nm: number;
  vertical: VStatus;
  inside: boolean;
}

export interface CoreHandle {
  version: string;
  count: number;
  skipped: number;
  /** Luftrum ved punktet (vandret inde, eller nærmere end nearNm). terrainFt/qnh: undefined = ukendt. */
  query(lon: number, lat: number, altFt: number, opts?: { terrainFt?: number; qnh?: number; nearNm?: number }): Hit[];
}

export async function loadCore(geojsonText: string): Promise<CoreHandle> {
  await init();
  const core = new AeroCore(geojsonText);
  return {
    version: AeroCore.version(),
    count: core.count(),
    skipped: core.skipped(),
    query(lon, lat, altFt, opts = {}) {
      const json = core.query(lon, lat, altFt, opts.terrainFt ?? NaN, opts.qnh ?? NaN, opts.nearNm ?? 0);
      return JSON.parse(json) as Hit[];
    },
  };
}
