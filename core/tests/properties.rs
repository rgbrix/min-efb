//! Egenskabsbaserede tests: regler, der skal holde for alle input.
use aerocore::geo::{distance_to_boundary_nm, point_in_polygon, Polygon};
use aerocore::vertical::{vertical_status, Limit, Ref, Side, Unit, VStatus, VertCtx};
use proptest::prelude::*;

fn rect(x0: f64, y0: f64, w: f64, h: f64) -> Polygon {
    vec![vec![[x0, y0], [x0 + w, y0], [x0 + w, y0 + h], [x0, y0 + h], [x0, y0]]]
}

proptest! {
    /// Et punkt strengt inde i et rektangel er inde; et punkt udenfor er ude.
    #[test]
    fn rectangle_containment(x0 in 2.0f64..14.0, y0 in 49.0f64..57.0, w in 0.01f64..1.0, h in 0.01f64..1.0,
                             fx in 0.01f64..0.99, fy in 0.01f64..0.99) {
        let p = rect(x0, y0, w, h);
        prop_assert!(point_in_polygon(x0 + fx * w, y0 + fy * h, &p));
        prop_assert!(!point_in_polygon(x0 + w + 0.001 + fx, y0 + fy * h, &p));
    }

    /// Ringens omløbsretning må ikke ændre svaret.
    #[test]
    fn winding_does_not_matter(x0 in 2.0f64..14.0, y0 in 49.0f64..57.0, w in 0.01f64..1.0, h in 0.01f64..1.0,
                               px in -0.5f64..1.5, py in -0.5f64..1.5) {
        let p = rect(x0, y0, w, h);
        let mut rev = p.clone();
        rev[0].reverse();
        let (x, y) = (x0 + px * w, y0 + py * h);
        prop_assert_eq!(point_in_polygon(x, y, &p), point_in_polygon(x, y, &rev));
    }

    /// Afstand er aldrig negativ, og inde i et rektangel er den højst den halve korte side.
    #[test]
    fn distance_bounds(x0 in 2.0f64..14.0, y0 in 49.0f64..57.0, w in 0.05f64..1.0, h in 0.05f64..1.0) {
        let p = rect(x0, y0, w, h);
        let d = distance_to_boundary_nm(x0 + w / 2.0, y0 + h / 2.0, &p);
        prop_assert!(d >= 0.0);
        prop_assert!(d <= h / 2.0 * 60.0 + 1e-6);
    }

    /// Konservative grænser omslutter altid de nominelle.
    #[test]
    fn conservative_envelope(v in 0.0f64..20000.0, unit in 0u8..3, r in 0u8..3,
                             terr in proptest::option::of(-30.0f64..2400.0), qnh in proptest::option::of(960.0f64..1060.0)) {
        let unit = [Unit::Ft, Unit::M, Unit::Fl][unit as usize];
        let reference = if unit == Unit::Fl { Ref::Std } else { [Ref::Gnd, Ref::Msl, Ref::Std][r as usize] };
        let l = Limit { value: if unit == Unit::Fl { v / 100.0 } else { v }, unit, reference };
        let c = VertCtx { terrain_ft: terr, qnh_hpa: qnh };
        prop_assert!(l.conservative_ft(&c, Side::Lower) <= l.nominal_ft(&c) + 1e-6);
        prop_assert!(l.conservative_ft(&c, Side::Upper) >= l.nominal_ft(&c) - 1e-6);
    }

    /// Strengt mellem nominelle grænser er altid Inside; langt over den konservative top altid Outside.
    #[test]
    fn vertical_consistency(lo in 0.0f64..5000.0, span in 500.0f64..10000.0, f in 0.01f64..0.99) {
        let lower = Limit { value: lo, unit: Unit::Ft, reference: Ref::Msl };
        let upper = Limit { value: lo + span, unit: Unit::Ft, reference: Ref::Msl };
        let c = VertCtx::default();
        prop_assert_eq!(vertical_status(lo + f * span, &lower, &upper, &c), VStatus::Inside);
        prop_assert_eq!(vertical_status(lo + span + 1.0, &lower, &upper, &c), VStatus::Outside);
    }
}
