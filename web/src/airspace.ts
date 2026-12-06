import type { ExpressionSpecification } from "maplibre-gl";

/** Farve pr. luftrumsgruppe. Typekoder fra openAIP (se pipeline/fetch_openaip.py). */
export const KIND_COLOR: ExpressionSpecification = [
  "match",
  ["get", "typeCode"],
  [4, 36], "#d0312d", // CTR, MCTR
  [7, 26], "#1f5fbf", // TMA, CTA
  [13, 23, 24, 14, 20], "#9b2fae", // ATZ, TIZ, TIA, MATZ, HTZ
  [5, 6], "#2f7f8f", // TMZ, RMZ
  [1, 2, 3, 8, 9, 12, 17, 18, 19, 25, 29, 31], "#e8590c", // R, D, P, TRA, TSA m.fl.
  [21, 28], "#5c940d", // svæveflyvning, sport
  "#6b6b6b",
];

export const DASHED: ExpressionSpecification = [
  "in",
  ["get", "typeCode"],
  ["literal", [1, 2, 3, 8, 9, 5, 6, 13, 23, 24]],
];

/** Vis luftrum, hvis den planlagte højde kan ligge inden for grænserne (konservative ft-værdier fra pipeline). */
export function altitudeFilter(altFt: number, all: boolean): ExpressionSpecification {
  if (all) return ["boolean", true];
  return ["all", ["<=", ["get", "loFt"], altFt], [">=", ["get", "hiFt"], altFt]];
}

export interface AirspaceProps {
  name: string;
  kind: string;
  cls: string;
  lower: string;
  upper: string;
  loFt: number;
  hiFt: number;
  flags: string[] | string;
  country: string;
}

const FLAG_TEXT: Record<string, string> = {
  byNotam: "aktiveres ved NOTAM",
  onDemand: "aktiv efter behov",
  onRequest: "efter anmodning",
  requestCompliance: "krav om tilladelse",
  specialAgreement: "særlig aftale",
};

export function flagsText(flags: string[] | string | undefined): string {
  if (!flags) return "";
  // MapLibre leverer arrays fra properties som JSON-streng
  const arr = Array.isArray(flags) ? flags : (() => { try { return JSON.parse(flags) as string[]; } catch { return []; } })();
  return arr.map((f) => FLAG_TEXT[f] ?? f).join(", ");
}

export function airspaceLine(p: AirspaceProps): string {
  const cls = p.cls ? ` · klasse ${p.cls}` : "";
  const fl = flagsText(p.flags);
  return `<div class="as"><b>${esc(p.name)}</b><br><span>${esc(p.kind)}${cls}</span><br><span class="lim">${esc(p.lower)} – ${esc(p.upper)}</span>${fl ? `<br><span class="flag">${esc(fl)}</span>` : ""}</div>`;
}

export function esc(s: unknown): string {
  return String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);
}
