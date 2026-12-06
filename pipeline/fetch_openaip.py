#!/usr/bin/env python3
"""Henter luftrum, flyvepladser og meldepunkter for Belgien og Danmark fra openAIP
og skriver normaliserede GeoJSON-filer til web/public/data/.

Kører i GitHub Actions med secret OPENAIP_API_KEY. Kun standardbiblioteket.
Fejler hårdt (exit 1), hvis data ser forkerte ud — en tom eller halv pakke må aldrig udgives.
"""
from __future__ import annotations

import datetime as dt
import json
import math
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

API = "https://api.core.openaip.net/api"
EXPORT = "https://storage.openaip.net/openaip-system-exports"
COUNTRIES = ["BE", "DK"]
OUT = Path(__file__).resolve().parent.parent / "web" / "public" / "data"

# Største terrænhøjde i dækningsområdet (Ardennerne ~2.277 ft) + margin.
# Bruges kun til at gøre højdefilteret konservativt for AGL-grænser.
MAX_TERRAIN_FT = 2400
MIN_TERRAIN_FT = -30  # lavtliggende land (DK/BE-polder) – skal matche core/src/vertical.rs
# Forskel mellem trykhøjde og højde over havet ved ekstremt tryk (958–1068 hPa ≈ ±1.500 ft).
# Skal matche FL_MARGIN_FT i core/src/vertical.rs – CI tjekker, at kort og kerne er enige.
FL_MARGIN_FT = 1500
# Hvor meget antallet af luftrum pr. land må ændre sig mod sidste udgivelse uden manuel godkendelse.
MAX_COUNT_CHANGE = 0.15
# Antal luftrum der må tabes pga. ødelagt geometri, før vi nægter at udgive.
MAX_BAD_GEOMETRY = 5

AIRSPACE_TYPES = {
    0: "Other", 1: "Restricted", 2: "Danger", 3: "Prohibited", 4: "CTR", 5: "TMZ",
    6: "RMZ", 7: "TMA", 8: "TRA", 9: "TSA", 10: "FIR", 11: "UIR", 12: "ADIZ",
    13: "ATZ", 14: "MATZ", 15: "Airway", 16: "MTR", 17: "Alert", 18: "Warning",
    19: "Protected", 20: "HTZ", 21: "Gliding sector", 22: "TRP", 23: "TIZ",
    24: "TIA", 25: "MTA", 26: "CTA", 27: "ACC sector", 28: "Sport/recreation",
    29: "Low overflight restriction", 30: "MRT", 31: "TFR", 32: "VFR sector",
    33: "FIS sector", 34: "LTA", 35: "UTA", 36: "MCTR",
}
ICAO_CLASS = {0: "A", 1: "B", 2: "C", 3: "D", 4: "E", 5: "F", 6: "G", 8: ""}
# Typer der ikke vises (dækker hele landet eller er irrelevante for VFR i lav højde)
SKIP_TYPES = {10, 11, 27, 15, 33}

KEY = os.environ.get("OPENAIP_API_KEY", "").strip()


def get_json(url: str, use_key: bool = True) -> dict | list:
    headers = {"Accept": "application/json", "User-Agent": "min-efb/0.1 (personal use)"}
    if use_key and KEY:
        headers["x-openaip-api-key"] = KEY
    req = urllib.request.Request(url, headers=headers)
    last_err = None
    for attempt in range(4):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return json.load(r)
        except urllib.error.HTTPError as e:
            last_err = e
            if e.code in (401, 403, 404):
                raise
            time.sleep(2 ** attempt)
        except urllib.error.URLError as e:
            last_err = e
            time.sleep(2 ** attempt)
    raise RuntimeError(f"Kunne ikke hente {url.split('?')[0]}: {last_err}")


def fetch_api(endpoint: str, country: str) -> list[dict]:
    items: list[dict] = []
    page = 1
    while True:
        q = urllib.parse.urlencode({"country": country, "page": page, "limit": 1000})
        data = get_json(f"{API}/{endpoint}?{q}")
        items += data.get("items", [])
        if page >= int(data.get("totalPages", 1) or 1):
            break
        page += 1
    return items


def fetch_export(suffix: str, country: str) -> list[dict]:
    """Reserve-vej: openAIP's daglige landeeksport (GeoJSON FeatureCollection)."""
    data = get_json(f"{EXPORT}/{country.lower()}_{suffix}.geojson", use_key=False)
    feats = data.get("features", []) if isinstance(data, dict) else []
    out = []
    for f in feats:
        p = dict(f.get("properties") or {})
        p["geometry"] = f.get("geometry")
        out.append(p)
    return out


def fetch(endpoint: str, suffix: str, country: str) -> tuple[list[dict], str]:
    if KEY:
        try:
            return fetch_api(endpoint, country), "api"
        except Exception as e:  # noqa: BLE001
            print(f"  ! API fejlede for {endpoint}/{country} ({e}); prøver landeeksport", file=sys.stderr)
    return fetch_export(suffix, country), "export"


UNIT = {0: "m", 1: "ft", 6: "FL"}
REF = {0: "GND", 1: "MSL", 2: "STD"}
# Erstatning når kilden mangler en grænse: hele søjlen (konservativt), og objektet får flaget "limitMissing".
MISSING = {"lo": {"value": 0.0, "unit": "ft", "ref": "GND"}, "hi": {"value": 999.0, "unit": "FL", "ref": "STD"}}


def lim_struct(lim: dict | None, side: str = "lo") -> dict:
    """Struktureret grænse til kernen (core/): value, unit (ft|m|FL), ref (GND|MSL|STD|UNK).
    Ukendt enhed antages at være meter (giver den største værdi), ukendt reference bliver UNK (= AGL i kernen)."""
    if not lim or lim.get("value") is None:
        return dict(MISSING[side])
    unit = UNIT.get(lim.get("unit"), "m")
    ref = REF.get(lim.get("referenceDatum"), "UNK")
    if unit == "FL":
        ref = "STD"
    return {"value": float(lim["value"]), "unit": unit, "ref": ref}


def struct_text(s: dict) -> str:
    v = int(round(s["value"]))
    u, r = s["unit"], s["ref"]
    if u == "FL":
        return f"FL{v:03d}"
    if r == "STD":  # trykhøjde i ft/m – ikke et flyveniveau
        return f"{v} {u} STD"
    if r == "GND" and v == 0:
        return "GND"
    return f"{v} {u} " + {"GND": "AGL", "MSL": "AMSL"}.get(r, "(ukendt reference)")


def limit_text(lim: dict | None, side: str = "lo") -> str:
    if not lim or lim.get("value") is None:
        return "? (mangler i kilden)"
    return struct_text(lim_struct(lim, side))


def struct_ft(s: dict, side: str) -> float:
    """Samme regel som Limit::conservative_ft i kernen uden kendt terræn og QNH."""
    v = s["value"] * {"ft": 1.0, "m": 3.28084, "FL": 100.0}[s["unit"]]
    if s["unit"] == "FL" or s["ref"] == "STD":
        return v - FL_MARGIN_FT if side == "lo" else v + FL_MARGIN_FT
    if s["ref"] in ("GND", "UNK"):
        return v + MIN_TERRAIN_FT if side == "lo" else v + MAX_TERRAIN_FT
    return v


def to_ft(lim: dict | None, side: str) -> int:
    """Konservativ højde i ft AMSL til kortfilteret. side='lo' giver laveste mulige, 'hi' højeste mulige."""
    ft = struct_ft(lim_struct(lim, side), side)
    return math.floor(ft) if side == "lo" else math.ceil(ft)


def norm_airspace(a: dict, country: str, fetched: str) -> dict | None:
    t = a.get("type")
    if t in SKIP_TYPES or not a.get("geometry"):
        return None
    lo, hi = a.get("lowerLimit"), a.get("upperLimit")
    flags = [k for k in ("byNotam", "onDemand", "onRequest", "requestCompliance", "specialAgreement") if a.get(k)]
    for side, lim in (("lo", lo), ("hi", hi)):
        if not lim or lim.get("value") is None:
            flags.append("limitMissing")
            print(f"  ! {country} {a.get('name')}: {side}-grænse mangler – bruger {MISSING[side]}", file=sys.stderr)
        elif lim.get("unit") not in UNIT or lim.get("referenceDatum") not in REF:
            flags.append("limitUnknown")
            print(f"  ! {country} {a.get('name')}: ukendt enhed/reference {lim} – tolkes konservativt", file=sys.stderr)
    return {
        "type": "Feature",
        "geometry": a["geometry"],
        "properties": {
            "id": a.get("_id"),
            "name": a.get("name", "?"),
            "kind": AIRSPACE_TYPES.get(t, f"type {t}"),
            "typeCode": t,
            "cls": ICAO_CLASS.get(a.get("icaoClass"), ""),
            "lower": limit_text(lo, "lo"),
            "upper": limit_text(hi, "hi"),
            "lo": lim_struct(lo, "lo"),
            "hi": lim_struct(hi, "hi"),
            "loFt": to_ft(lo, "lo"),
            "hiFt": to_ft(hi, "hi"),
            "flags": flags,
            "country": country,
            "source": "openAIP",
            "license": "CC BY-NC 4.0",
            "fetchedAt": fetched,
        },
    }


def norm_point(p: dict, kind: str, country: str, fetched: str) -> dict | None:
    g = p.get("geometry")
    if not g:
        return None
    props = {"id": p.get("_id"), "name": p.get("name", "?"), "kind": kind, "country": country,
             "source": "openAIP", "license": "CC BY-NC 4.0", "fetchedAt": fetched}
    if kind == "airport":
        el = p.get("elevation") or {}
        props["icao"] = p.get("icaoCode") or ""
        props["elevFt"] = round(float(el.get("value") or 0) * (3.28084 if el.get("unit") == 0 else 1))
        props["freqs"] = [
            {"name": f.get("name") or "", "value": f.get("value"), "primary": bool(f.get("primary"))}
            for f in (p.get("frequencies") or []) if f.get("value")
        ]
        props["typeCode"] = p.get("type")
    if kind == "reporting-point":
        props["compulsory"] = bool(p.get("compulsory"))
    return {"type": "Feature", "geometry": g, "properties": props}


def check_geom(f: dict) -> bool:
    g = f["geometry"]
    if g.get("type") == "Polygon":
        rings = g.get("coordinates") or []
    elif g.get("type") == "MultiPolygon":
        rings = [r for poly in g.get("coordinates") or [] for r in poly]
    else:
        return False
    for r in rings:
        if len(r) < 4:
            return False
        if r[0] != r[-1]:
            r.append(r[0])  # luk ringen
    return True


def normalize_airspaces(raw: list[dict], c: str, fetched: str) -> tuple[list[dict], dict]:
    """Normaliserer og tæller alt, der falder fra, med årsag. Intet forsvinder stille."""
    out, dropped = [], {"skipType": 0, "noGeometry": [], "badGeometry": []}
    for i in raw:
        if i.get("type") in SKIP_TYPES:
            dropped["skipType"] += 1
            continue
        f = norm_airspace(i, c, fetched)
        if f is None:
            dropped["noGeometry"].append(i.get("name", "?"))
        elif not check_geom(f):
            dropped["badGeometry"].append(i.get("name", "?"))
        else:
            out.append(f)
    for why in ("noGeometry", "badGeometry"):
        for n in dropped[why]:
            print(f"  ! {c} {n}: droppet ({why})", file=sys.stderr)
    return out, dropped


def previous_counts() -> dict:
    """Sidste udgivne meta.json (fra PREV_META_URL). Tom hvis der ikke er en."""
    url = os.environ.get("PREV_META_URL", "").strip()
    if not url:
        return {}
    try:
        m = get_json(url, use_key=False)
        return {c: v.get("airspaces", 0) for c, v in (m.get("countsByCountry") or {}).items()}
    except Exception as e:  # noqa: BLE001
        print(f"  (ingen tidligere meta.json: {e})", file=sys.stderr)
        return {}


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    fetched = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%MZ")
    allow_change = os.environ.get("ALLOW_COUNT_CHANGE", "").lower() in ("1", "true", "yes")
    prev = previous_counts()
    asp, apt, rpp = [], [], []
    sources, by_country, drops = {}, {}, {}
    for c in COUNTRIES:
        a, s1 = fetch("airspaces", "asp", c)
        b, s2 = fetch("airports", "apt", c)
        r, s3 = fetch("reporting-points", "rpp", c)
        sources[c] = {"airspaces": s1, "airports": s2, "reportingPoints": s3}
        na, dropped = normalize_airspaces(a, c, fetched)
        bad = len(dropped["noGeometry"]) + len(dropped["badGeometry"])
        drops[c] = {"skipType": dropped["skipType"], "noGeometry": len(dropped["noGeometry"]),
                    "badGeometry": len(dropped["badGeometry"]), "names": dropped["noGeometry"] + dropped["badGeometry"]}
        if bad > MAX_BAD_GEOMETRY:
            print(f"FEJL: {bad} luftrum i {c} har ingen/ødelagt geometri — udgiver ikke.", file=sys.stderr)
            return 1
        nb = [x for x in (norm_point(i, "airport", c, fetched) for i in b) if x]
        nr = [x for x in (norm_point(i, "reporting-point", c, fetched) for i in r) if x]
        print(f"{c}: {len(na)} luftrum, {len(nb)} flyvepladser, {len(nr)} meldepunkter ({sources[c]})")
        # Sanity: et land med under 15 luftrum eller 10 flyvepladser er en fejl, ikke data.
        if len(na) < 15 or len(nb) < 10:
            print(f"FEJL: for få objekter for {c} — udgiver ikke.", file=sys.stderr)
            return 1
        if prev.get(c):
            change = abs(len(na) - prev[c]) / prev[c]
            if change > MAX_COUNT_CHANGE and not allow_change:
                print(f"FEJL: {c} har {len(na)} luftrum mod {prev[c]} sidst ({change:.0%}). "
                      "Tjek data, og kør workflowet manuelt med allow_count_change, hvis ændringen er ægte.",
                      file=sys.stderr)
                return 1
        by_country[c] = {"airspaces": len(na), "airports": len(nb), "reportingPoints": len(nr)}
        asp += na
        apt += nb
        rpp += nr

    for name, feats in (("airspaces", asp), ("airports", apt), ("reporting_points", rpp)):
        (OUT / f"{name}.geojson").write_text(
            json.dumps({"type": "FeatureCollection", "features": feats}, separators=(",", ":")),
            encoding="utf-8")

    meta = {
        "fetchedAt": fetched,
        "countries": COUNTRIES,
        "counts": {"airspaces": len(asp), "airports": len(apt), "reportingPoints": len(rpp)},
        "countsByCountry": by_country,
        "dropped": drops,
        "limitFlags": sum(1 for f in asp if {"limitMissing", "limitUnknown"} & set(f["properties"]["flags"])),
        "flMarginFt": FL_MARGIN_FT,
        "sources": sources,
        "attribution": "Luftfartsdata: openAIP (CC BY-NC 4.0). Kun til privat, ikke-kommerciel brug.",
    }
    (OUT / "meta.json").write_text(json.dumps(meta, ensure_ascii=False, indent=1), encoding="utf-8")
    print(json.dumps(meta, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
