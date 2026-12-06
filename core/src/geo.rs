//! Vandret geometri: punkt i polygon og afstand til grænse.
//! Koordinater er [lon, lat] i grader (WGS84), som i GeoJSON.

pub type Ring = Vec<[f64; 2]>;
/// Første ring er yderkant, resten er huller.
pub type Polygon = Vec<Ring>;

pub const NM_PER_DEG_LAT: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rel {
    Inside,
    Edge,
    Outside,
}

/// Lige-ulige-reglen (ray casting), med særskilt svar for punkter på kanten.
pub fn ring_relation(lon: f64, lat: f64, ring: &[[f64; 2]]) -> Rel {
    let n = ring.len();
    if n < 3 {
        return Rel::Outside;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let [xi, yi] = ring[i];
        let [xj, yj] = ring[j];
        if on_segment(lon, lat, xi, yi, xj, yj) {
            return Rel::Edge;
        }
        if (yi > lat) != (yj > lat) {
            let x_cross = xi + (lat - yi) * (xj - xi) / (yj - yi);
            if lon < x_cross {
                inside = !inside;
            }
        }
        j = i;
    }
    if inside { Rel::Inside } else { Rel::Outside }
}

/// Et punkt præcis på kanten tæller som inde, fordi vi hellere vil advare for meget end for lidt.
pub fn point_in_ring(lon: f64, lat: f64, ring: &[[f64; 2]]) -> bool {
    ring_relation(lon, lat, ring) != Rel::Outside
}

fn on_segment(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> bool {
    const EPS: f64 = 1e-12;
    let cross = (bx - ax) * (py - ay) - (by - ay) * (px - ax);
    if cross.abs() > EPS {
        return false;
    }
    px >= ax.min(bx) - EPS && px <= ax.max(bx) + EPS && py >= ay.min(by) - EPS && py <= ay.max(by) + EPS
}

pub fn point_in_polygon(lon: f64, lat: f64, poly: &Polygon) -> bool {
    match poly.split_first() {
        None => false,
        // På kanten af et hul er man også på kanten af luftrummet = inde.
        Some((outer, holes)) => {
            point_in_ring(lon, lat, outer) && !holes.iter().any(|h| ring_relation(lon, lat, h) == Rel::Inside)
        }
    }
}

/// Mindste afstand i NM fra punktet til en polygonkant (yderkant og huller).
/// Lokal ækvirektangulær projektion omkring punktet – præcis nok på de afstande,
/// hvor en advarsel betyder noget (under ~50 NM).
pub fn distance_to_boundary_nm(lon: f64, lat: f64, poly: &Polygon) -> f64 {
    let k = lat.to_radians().cos() * NM_PER_DEG_LAT;
    let proj = |p: &[f64; 2]| ((p[0] - lon) * k, (p[1] - lat) * NM_PER_DEG_LAT);
    let mut best = f64::INFINITY;
    for ring in poly {
        for w in ring.windows(2) {
            let (a, b) = (proj(&w[0]), proj(&w[1]));
            best = best.min(dist_origin_to_segment(a, b));
        }
        // Også den lukkende kant, hvis ringen ikke er lukket
        if let (Some(f), Some(l)) = (ring.first(), ring.last()) {
            if f != l {
                best = best.min(dist_origin_to_segment(proj(l), proj(f)));
            }
        }
    }
    best
}

fn dist_origin_to_segment(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 { 0.0 } else { (-(a.0 * dx + a.1 * dy) / len2).clamp(0.0, 1.0) };
    let (px, py) = (a.0 + t * dx, a.1 + t * dy);
    (px * px + py * py).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Polygon {
        vec![vec![[5.0, 51.0], [6.0, 51.0], [6.0, 52.0], [5.0, 52.0], [5.0, 51.0]]]
    }

    #[test]
    fn inside_outside_edge() {
        let p = square();
        assert!(point_in_polygon(5.5, 51.5, &p));
        assert!(!point_in_polygon(6.5, 51.5, &p));
        assert!(point_in_polygon(5.0, 51.5, &p)); // på kanten = inde
    }

    #[test]
    fn hole_is_outside() {
        let mut p = square();
        p.push(vec![[5.4, 51.4], [5.6, 51.4], [5.6, 51.6], [5.4, 51.6], [5.4, 51.4]]);
        assert!(!point_in_polygon(5.5, 51.5, &p));
        assert!(point_in_polygon(5.2, 51.2, &p));
    }

    #[test]
    fn hole_edge_counts_as_inside() {
        let mut p = square();
        p.push(vec![[5.4, 51.4], [5.6, 51.4], [5.6, 51.6], [5.4, 51.6], [5.4, 51.4]]);
        assert!(point_in_polygon(5.4, 51.5, &p));
    }

    #[test]
    fn open_ring_distance_uses_closing_edge() {
        let p: Polygon = vec![vec![[5.0, 51.0], [6.0, 51.0], [6.0, 52.0], [5.0, 52.0]]];
        let d = distance_to_boundary_nm(5.0 - 0.01, 51.5, &p);
        assert!(d < 0.7, "{d}");
    }

    #[test]
    fn distance_one_minute_of_latitude_is_one_nm() {
        let p = square();
        let d = distance_to_boundary_nm(5.5, 51.0 - 1.0 / 60.0, &p);
        assert!((d - 1.0).abs() < 0.01, "{d}");
    }
}
