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
    assert f.to_ft({"value": 2000, "unit": 1, "referenceDatum": 0}, "lo") == 2000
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


if __name__ == "__main__":
    for name, fn in list(globals().items()):
        if name.startswith("test_"):
            fn()
            print("ok", name)
