"""Tests af normaliseringen uden netværk: python3 -m pytest pipeline -q  (eller python3 pipeline/test_fetch_openaip.py)"""
import importlib.util
import json
from pathlib import Path

spec = importlib.util.spec_from_file_location("f", Path(__file__).with_name("fetch_openaip.py"))
f = importlib.util.module_from_spec(spec)
spec.loader.exec_module(f)

SQUARE = {"type": "Polygon", "coordinates": [[[5.0, 51.0], [5.2, 51.0], [5.2, 51.2], [5.0, 51.2], [5.0, 51.0]]]}


def asp(t=4, cls=3, lo=(0, 1, 0), hi=(2500, 1, 1), name="TEST CTR"):
    return {"_id": "x", "name": name, "type": t, "icaoClass": cls, "geometry": json.loads(json.dumps(SQUARE)),
            "lowerLimit": {"value": lo[0], "unit": lo[1], "referenceDatum": lo[2]},
            "upperLimit": {"value": hi[0], "unit": hi[1], "referenceDatum": hi[2]}, "byNotam": True}


def test_limits_text():
    assert f.limit_text({"value": 0, "unit": 1, "referenceDatum": 0}) == "GND"
    assert f.limit_text({"value": 1500, "unit": 1, "referenceDatum": 1}) == "1500 ft AMSL"
    assert f.limit_text({"value": 2000, "unit": 1, "referenceDatum": 0}) == "2000 ft AGL"
    assert f.limit_text({"value": 55, "unit": 6, "referenceDatum": 2}) == "FL055"


def test_conservative_feet():
    # AGL-top hæves med max terræn, FL-grænser får trykmargin begge veje
    assert f.to_ft({"value": 2000, "unit": 1, "referenceDatum": 0}, "hi") == 2000 + f.MAX_TERRAIN_FT
    assert f.to_ft({"value": 2000, "unit": 1, "referenceDatum": 0}, "lo") == 2000 + f.MIN_TERRAIN_FT
    assert f.to_ft({"value": 45, "unit": 6, "referenceDatum": 2}, "lo") == 4500 - f.FL_MARGIN_FT
    assert f.to_ft({"value": 45, "unit": 6, "referenceDatum": 2}, "hi") == 4500 + f.FL_MARGIN_FT
    assert f.to_ft({"value": 1500, "unit": 1, "referenceDatum": 1}, "lo") == 1500


def test_norm_airspace_and_skip():
    a = f.norm_airspace(asp(), "BE", "t")
    p = a["properties"]
    assert p["kind"] == "CTR" and p["cls"] == "D" and p["lower"] == "GND" and p["upper"] == "2500 ft AMSL"
    assert p["flags"] == ["byNotam"] and p["source"] == "openAIP"
    assert p["lo"] == {"value": 0.0, "unit": "ft", "ref": "GND"}
    assert p["hi"] == {"value": 2500.0, "unit": "ft", "ref": "MSL"}
    assert f.norm_airspace(asp(t=10), "BE", "t") is None  # FIR vises ikke


def test_flight_level_struct():
    assert f.lim_struct({"value": 55, "unit": 6, "referenceDatum": 2}) == {"value": 55.0, "unit": "FL", "ref": "STD"}


def test_ring_is_closed():
    feat = f.norm_airspace(asp(), "BE", "t")
    feat["geometry"]["coordinates"][0].pop()  # åben ring
    assert f.check_geom(feat)
    ring = feat["geometry"]["coordinates"][0]
    assert ring[0] == ring[-1]


def test_ft_std_is_not_flight_level():
    # QA-fund: 5500 ft med reference STD må ikke blive til FL5500 / 550.000 ft
    lim = {"value": 5500, "unit": 1, "referenceDatum": 2}
    assert f.limit_text(lim) == "5500 ft STD"
    assert f.to_ft(lim, "lo") == 5500 - f.FL_MARGIN_FT
    assert f.to_ft(lim, "hi") == 5500 + f.FL_MARGIN_FT
    assert f.lim_struct(lim) == {"value": 5500.0, "unit": "ft", "ref": "STD"}


def test_margin_matches_core():
    src = (Path(__file__).parent.parent / "core" / "src" / "vertical.rs").read_text()
    assert f"pub const FL_MARGIN_FT: f64 = {f.FL_MARGIN_FT:.1f};" in src
    assert f"pub const MAX_TERRAIN_FT: f64 = {f.MAX_TERRAIN_FT:.1f};" in src
    assert f"pub const MIN_TERRAIN_FT: f64 = {f.MIN_TERRAIN_FT:.1f};" in src


def test_missing_limit_is_conservative_and_flagged():
    a = asp()
    a["upperLimit"] = None
    p = f.norm_airspace(a, "BE", "t")["properties"]
    assert "limitMissing" in p["flags"]
    assert p["hi"] == {"value": 999.0, "unit": "FL", "ref": "STD"}
    assert p["hiFt"] >= 99900 and p["upper"].startswith("?")


def test_unknown_reference_is_flagged():
    p = f.norm_airspace(asp(hi=(2500, 1, 7)), "BE", "t")["properties"]
    assert "limitUnknown" in p["flags"] and p["hi"]["ref"] == "UNK"
    assert p["hiFt"] == 2500 + f.MAX_TERRAIN_FT


def test_drops_are_counted():
    bad = asp(name="BROKEN")
    bad["geometry"]["coordinates"][0] = [[5.0, 51.0], [5.1, 51.0]]
    nogeo = asp(name="NOGEO")
    nogeo["geometry"] = None
    out, d = f.normalize_airspaces([asp(), asp(t=10), bad, nogeo], "BE", "t")
    assert len(out) == 1 and d["skipType"] == 1
    assert d["badGeometry"] == ["BROKEN"] and d["noGeometry"] == ["NOGEO"]


if __name__ == "__main__":
    for name, fn in list(globals().items()):
        if name.startswith("test_"):
            fn()
            print("ok", name)
