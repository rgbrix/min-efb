//! Golden tests mod de rigtige data.
//!
//! Kør:  AEROCORE_DATA=../web/public/data/airspaces.geojson cargo test --test golden -- --nocapture
//! Valgfrit: AEROCORE_REPORT_MD=sti.md  AEROCORE_REPORT_JSON=sti.json
//!
//! Kun punkter med "expected" udfyldt af Rene kan fejle testen.
//! For alle punkter skrives kernens svar i rapporten, så de kan tjekkes mod eAIP.

use aerocore::vertical::{VStatus, VertCtx};
use aerocore::Core;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct File {
    cases: Vec<Case>,
}

#[derive(Deserialize, Serialize, Clone)]
struct Case {
    id: String,
    description: String,
    lon: f64,
    lat: f64,
    alt_ft: f64,
    /// Præcist luftrumsnavn (som i data, store/små bogstaver ligegyldigt).
    airspace: String,
    kind: Option<String>,
    /// Det geometrien peger på – kun til Renes tjek, aldrig facit.
    #[serde(default)]
    proposed: Option<String>,
    expected: Option<String>,
    eaip_ref: Option<String>,
    verified_by: Option<String>,
}

#[derive(Serialize)]
struct Row {
    #[serde(flatten)]
    case: Case,
    core_answer: String,
    matched: Vec<String>,
    result: String,
}

fn answer(core: &Core, c: &Case) -> (String, Vec<String>) {
    let hits = core.query(c.lon, c.lat, c.alt_ft, &VertCtx::default(), 30.0);
    let rel: Vec<_> = hits
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case(c.airspace.trim()))
        .filter(|h| c.kind.as_ref().is_none_or(|k| h.kind.eq_ignore_ascii_case(k)))
        .collect();
    let matched = rel
        .iter()
        .map(|h| format!("{} [{}{}] {}–{} · {} · {:.1} NM til grænse", h.name, h.kind,
            if h.cls.is_empty() { String::new() } else { format!(" {}", h.cls) }, h.lower, h.upper,
            if h.horizontal { "vandret inde" } else { "vandret ude" }, h.distance_nm))
        .collect();
    let ans = if rel.is_empty() {
        "IKKE FUNDET"
    } else if rel.iter().any(|h| h.horizontal && h.vertical == VStatus::Inside) {
        "inside"
    } else if rel.iter().any(|h| h.inside) {
        "possible"
    } else {
        "outside"
    };
    (ans.to_string(), matched)
}

#[test]
fn golden() {
    let cases: File = serde_json::from_str(include_str!("golden/points.json")).expect("points.json er ugyldig");
    let Ok(path) = std::env::var("AEROCORE_DATA") else {
        eprintln!("AEROCORE_DATA ikke sat – golden tests springes over (kører i CI efter datahentning).");
        return;
    };
    let text = std::fs::read_to_string(&path).expect("kan ikke læse data");
    let (core, skipped) = Core::from_geojson(&text).expect("kan ikke parse data");
    assert_eq!(skipped, 0, "kernen sprang {skipped} luftrum over – data har mangler");
    let min: usize = std::env::var("AEROCORE_MIN_AIRSPACES").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
    assert!(core.airspaces.len() >= min, "for få luftrum i data: {}", core.airspaces.len());

    let mut rows = Vec::new();
    let mut failures = Vec::new();
    for c in &cases.cases {
        let (ans, matched) = answer(&core, c);
        let result = match (c.expected.as_deref(), ans.as_str()) {
            // Et luftrum, der forsvinder fra data, er altid en fejl – også før Rene har bekræftet punktet.
            (_, "IKKE FUNDET") => {
                failures.push(format!("{}: luftrummet '{}' findes ikke inden for 30 NM", c.id, c.airspace));
                "FEJL".to_string()
            }
            (None, a) => match c.proposed.as_deref() {
                Some(p) if p == a || (p == "inside" && a == "possible") => "ubekræftet".to_string(),
                Some(_) => "ubekræftet – kernen afviger fra forslaget".to_string(),
                None => "ubekræftet".to_string(),
            },
            (Some("inside"), "inside" | "possible") => "ok".to_string(),
            (Some("outside"), "outside") => "ok".to_string(),
            (Some("outside"), "possible") => "ok (kernen er konservativ)".to_string(),
            (Some(e), a) => {
                failures.push(format!("{}: eAIP siger {e}, kernen siger {a} – {}", c.id, c.description));
                "FEJL".to_string()
            }
        };
        rows.push(Row { case: c.clone(), core_answer: ans, matched, result });
    }

    let verified = rows.iter().filter(|r| r.case.expected.is_some()).count();
    let ok = rows.iter().filter(|r| r.result.starts_with("ok")).count();
    let mut md = format!(
        "## Golden tests (aerocore {})\n\n{} luftrum indlæst, {} sprunget over. **{} af {} punkter bekræftet mod eAIP, {} ok, {} fejl.**\n\n| ID | Punkt | Højde | Tjekker | Kernen siger | eAIP | Resultat |\n|---|---|---|---|---|---|---|\n",
        env!("CARGO_PKG_VERSION"), core.airspaces.len(), skipped, verified, rows.len(), ok, failures.len()
    );
    for r in &rows {
        md.push_str(&format!(
            "| {} | {} ({:.3}, {:.3}) | {} ft | {} {} | {}<br>{} | {} | {} |\n",
            r.case.id, r.case.description, r.case.lat, r.case.lon, r.case.alt_ft, r.case.airspace,
            r.case.kind.clone().unwrap_or_default(), r.core_answer, r.matched.join("<br>"),
            r.case.expected.clone().unwrap_or_else(|| "–".into()), r.result
        ));
    }
    println!("{md}");
    if let Ok(p) = std::env::var("AEROCORE_REPORT_MD") {
        std::fs::write(p, &md).unwrap();
    }
    if let Ok(p) = std::env::var("AEROCORE_REPORT_JSON") {
        let summary = serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"), "total": rows.len(), "verified": verified,
            "ok": ok, "failed": failures.len(), "rows": rows,
        });
        std::fs::write(p, serde_json::to_string(&summary).unwrap()).unwrap();
    }
    assert!(failures.is_empty(), "Golden tests fejlede:\n{}", failures.join("\n"));
}


/// Kortfilteret (pipeline loFt/hiFt) skal altid dække kernens konservative grænser,
/// ellers kan kortet skjule et luftrum, kernen ville kalde "muligt inde".
#[test]
fn map_filter_covers_core_bounds() {
    let Ok(path) = std::env::var("AEROCORE_DATA") else { return };
    let text = std::fs::read_to_string(&path).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&text).unwrap();
    let (core, _) = Core::from_geojson(&text).unwrap();
    let feats = raw["features"].as_array().unwrap();
    let mut bad = Vec::new();
    for a in &core.airspaces {
        let f = feats.iter().find(|f| f["properties"]["id"].as_str() == Some(a.id.as_str())).expect("id mangler i data");
        let lo_ft = f["properties"]["loFt"].as_f64().unwrap();
        let hi_ft = f["properties"]["hiFt"].as_f64().unwrap();
        let (lo_c, hi_c) = a.conservative_bounds_ft();
        if lo_ft > lo_c + 1.0 || hi_ft < hi_c - 1.0 {
            bad.push(format!("{}: kort {lo_ft}–{hi_ft} ft, kerne {lo_c:.0}–{hi_c:.0} ft", a.name));
        }
    }
    assert!(bad.is_empty(), "Kortfilter og kerne er uenige ({}):\n{}", bad.len(), bad.join("\n"));
}
