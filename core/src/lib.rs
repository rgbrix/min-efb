//! aerocore – navigationskernen i min-efb.
//!
//! Al logik om luftrum i 3D ligger her, så web og (senere) iPad regner ens.
//! Kernen læser den GeoJSON, som `pipeline/fetch_openaip.py` laver.

pub mod geo;
pub mod vertical;

use geo::{distance_to_boundary_nm, point_in_polygon, Polygon};
use serde::{Deserialize, Serialize};
use vertical::{vertical_status, Limit, VStatus, VertCtx};

#[derive(Debug, Clone, Serialize)]
pub struct Airspace {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub cls: String,
    pub country: String,
    pub lower: Limit,
    pub upper: Limit,
    pub polygons: Vec<Polygon>,
    pub flags: Vec<String>,
    /// Indhylningsboks [min_lon, min_lat, max_lon, max_lat] til hurtig frasortering.
    pub bbox: [f64; 4],
}

#[derive(Debug, Clone, Serialize)]
pub struct Hit {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub cls: String,
    pub lower: String,
    pub upper: String,
    pub flags: Vec<String>,
    /// Vandret inde i luftrummet.
    pub horizontal: bool,
    /// Afstand til nærmeste grænse i NM (inde eller ude).
    pub distance_nm: f64,
    pub vertical: VStatus,
    /// Samlet vurdering: vandret inde og lodret Inside/Possible.
    pub inside: bool,
}

#[derive(Debug)]
pub struct Core {
    pub airspaces: Vec<Airspace>,
}

#[derive(Deserialize)]
struct Fc {
    features: Vec<Feature>,
}
#[derive(Deserialize)]
struct Feature {
    geometry: Option<serde_json::Value>,
    properties: Props,
}

/// Kun Polygon og MultiPolygon er luftrum; alt andet ignoreres (og tælles).
fn polygons_of(g: Option<serde_json::Value>) -> Option<Vec<Polygon>> {
    let g = g?;
    let coords = g.get("coordinates")?.clone();
    let polys = match g.get("type")?.as_str()? {
        "Polygon" => serde_json::from_value::<Polygon>(coords).ok().map(|p| vec![p]),
        "MultiPolygon" => serde_json::from_value::<Vec<Polygon>>(coords).ok(),
        _ => None,
    }?;
    // Luk ringe og fjern ubrugelige. En polygon uden gyldig yderkant tæller som fejl.
    let mut out = Vec::new();
    for poly in polys {
        let mut rings = poly.into_iter().map(|mut r| {
            if r.len() >= 3 && r.first() != r.last() {
                let f = r[0];
                r.push(f);
            }
            r
        });
        let outer = rings.next()?;
        if outer.len() < 4 {
            return None;
        }
        let mut p = vec![outer];
        p.extend(rings.filter(|r| r.len() >= 4));
        out.push(p);
    }
    if out.is_empty() { None } else { Some(out) }
}
#[derive(Deserialize)]
struct Props {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    cls: String,
    #[serde(default)]
    country: String,
    lo: Option<Limit>,
    hi: Option<Limit>,
    #[serde(default)]
    flags: Vec<String>,
}

fn bbox_of(polys: &[Polygon]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in polys.iter().flat_map(|p| p.iter()).flat_map(|r| r.iter()) {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b
}

impl Airspace {
    /// Konservative grænser i ft AMSL uden kendt terræn og QNH – det, kortfilteret mindst skal dække.
    pub fn conservative_bounds_ft(&self) -> (f64, f64) {
        let ctx = VertCtx::default();
        (
            self.lower.conservative_ft(&ctx, vertical::Side::Lower),
            self.upper.conservative_ft(&ctx, vertical::Side::Upper),
        )
    }
}

impl Core {
    /// Indlæs luftrum. Luftrum uden strukturerede grænser springes over og tælles.
    pub fn from_geojson(text: &str) -> Result<(Core, usize), String> {
        let fc: Fc = serde_json::from_str(text).map_err(|e| format!("Ugyldig GeoJSON: {e}"))?;
        let mut skipped = 0;
        let mut airspaces = Vec::with_capacity(fc.features.len());
        for f in fc.features {
            let Some(polygons) = polygons_of(f.geometry) else {
                skipped += 1;
                continue;
            };
            let (Some(lower), Some(upper)) = (f.properties.lo, f.properties.hi) else {
                skipped += 1;
                continue;
            };
            let p = f.properties;
            airspaces.push(Airspace {
                id: p.id.unwrap_or_else(|| p.name.clone()),
                bbox: bbox_of(&polygons),
                name: p.name,
                kind: p.kind,
                cls: p.cls,
                country: p.country,
                lower,
                upper,
                polygons,
                flags: p.flags,
            });
        }
        Ok((Core { airspaces }, skipped))
    }

    /// Alle luftrum, punktet ligger vandret i, eller som er nærmere end `near_nm`.
    /// Sorteret: dem du er inde i først, derefter efter underkant.
    pub fn query(&self, lon: f64, lat: f64, alt_ft_amsl: f64, ctx: &VertCtx, near_nm: f64) -> Vec<Hit> {
        let pad = near_nm / 60.0 / lat.to_radians().cos().max(0.1);
        let mut hits: Vec<Hit> = self
            .airspaces
            .iter()
            .filter(|a| {
                lon >= a.bbox[0] - pad && lon <= a.bbox[2] + pad && lat >= a.bbox[1] - near_nm / 60.0 && lat <= a.bbox[3] + near_nm / 60.0
            })
            .filter_map(|a| {
                let horizontal = a.polygons.iter().any(|p| point_in_polygon(lon, lat, p));
                let distance_nm = a.polygons.iter().map(|p| distance_to_boundary_nm(lon, lat, p)).fold(f64::INFINITY, f64::min);
                if !horizontal && distance_nm > near_nm {
                    return None;
                }
                let vertical = vertical_status(alt_ft_amsl, &a.lower, &a.upper, ctx);
                Some(Hit {
                    id: a.id.clone(),
                    name: a.name.clone(),
                    kind: a.kind.clone(),
                    cls: a.cls.clone(),
                    lower: a.lower.text(),
                    upper: a.upper.text(),
                    flags: a.flags.clone(),
                    horizontal,
                    distance_nm,
                    vertical,
                    inside: horizontal && vertical != VStatus::Outside,
                })
            })
            .collect();
        hits.sort_by(|x, y| {
            y.inside
                .cmp(&x.inside)
                .then(y.horizontal.cmp(&x.horizontal))
                .then(x.distance_nm.partial_cmp(&y.distance_nm).unwrap_or(std::cmp::Ordering::Equal))
        });
        hits
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    pub struct AeroCore {
        core: Core,
        skipped: usize,
    }

    #[wasm_bindgen]
    impl AeroCore {
        #[wasm_bindgen(constructor)]
        pub fn new(geojson: &str) -> Result<AeroCore, JsValue> {
            let (core, skipped) = Core::from_geojson(geojson).map_err(|e| JsValue::from_str(&e))?;
            Ok(AeroCore { core, skipped })
        }

        pub fn count(&self) -> usize {
            self.core.airspaces.len()
        }

        pub fn skipped(&self) -> usize {
            self.skipped
        }

        pub fn version() -> String {
            env!("CARGO_PKG_VERSION").to_string()
        }

        /// Returnerer JSON (liste af Hit). terrain_ft/qnh_hpa: NaN = ukendt.
        pub fn query(&self, lon: f64, lat: f64, alt_ft_amsl: f64, terrain_ft: f64, qnh_hpa: f64, near_nm: f64) -> String {
            let ctx = VertCtx {
                terrain_ft: if terrain_ft.is_nan() { None } else { Some(terrain_ft) },
                qnh_hpa: if qnh_hpa.is_nan() { None } else { Some(qnh_hpa) },
            };
            serde_json::to_string(&self.core.query(lon, lat, alt_ft_amsl, &ctx, near_nm)).unwrap_or_else(|_| "[]".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_ring_is_closed_on_load() {
        let fc = r#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"Polygon","coordinates":[[[5.0,51.0],[5.2,51.0],[5.2,51.2],[5.0,51.2]]]},
          "properties":{"name":"OPEN","lo":{"value":0,"unit":"ft","ref":"GND"},"hi":{"value":2500,"unit":"ft","ref":"MSL"}}}]}"#;
        let (core, skipped) = Core::from_geojson(fc).unwrap();
        assert_eq!(skipped, 0);
        let r = &core.airspaces[0].polygons[0][0];
        assert_eq!(r.first(), r.last());
    }

    const FC: &str = r#"{"type":"FeatureCollection","features":[
      {"type":"Feature","geometry":{"type":"Polygon","coordinates":[[[5.0,51.0],[5.2,51.0],[5.2,51.2],[5.0,51.2],[5.0,51.0]]]},
       "properties":{"id":"a","name":"TEST CTR","kind":"CTR","cls":"D","country":"BE",
         "lo":{"value":0,"unit":"ft","ref":"GND"},"hi":{"value":2500,"unit":"ft","ref":"MSL"},"flags":[]}},
      {"type":"Feature","geometry":{"type":"Point","coordinates":[5,51]},"properties":{"name":"punkt"}}
    ]}"#;

    #[test]
    fn loads_and_queries() {
        let (core, skipped) = Core::from_geojson(FC).unwrap();
        assert_eq!(core.airspaces.len(), 1);
        assert_eq!(skipped, 1);
        let ctx = VertCtx::default();
        let h = core.query(5.1, 51.1, 1500.0, &ctx, 0.0);
        assert_eq!(h.len(), 1);
        assert!(h[0].inside);
        let h = core.query(5.1, 51.1, 3500.0, &ctx, 0.0);
        assert!(!h[0].inside && h[0].horizontal);
        assert!(core.query(6.0, 51.1, 1500.0, &ctx, 1.0).is_empty());
        // 0,5 NM syd for grænsen, med 1 NM søgeradius: med, men ikke inde
        let h = core.query(5.1, 51.0 - 0.5 / 60.0, 1500.0, &ctx, 1.0);
        assert_eq!(h.len(), 1);
        assert!(!h[0].inside);
        assert!((h[0].distance_nm - 0.5).abs() < 0.01);
    }
}
