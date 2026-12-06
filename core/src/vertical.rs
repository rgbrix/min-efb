//! Lodrette grænser. Alle højder regnes om til ft AMSL.
//!
//! Når terrænhøjde eller QNH ikke er kendt, regner kernen med to værdier:
//! en *nominel* (terræn 0 ft, QNH 1013,25) og en *konservativ*, der gør luftrummet
//! så stort, som det realistisk kan være. Et punkt er "Inside", hvis det er inde nominelt,
//! og "Possible", hvis det kun er inde i den konservative udgave.

use serde::{Deserialize, Serialize};

pub const FT_PER_M: f64 = 3.280_84;
/// Højeste terræn i dækningsområdet (Ardennerne ~2.277 ft) + margin.
pub const MAX_TERRAIN_FT: f64 = 2400.0;
/// Laveste terræn (Holland ligger under havet) – bruges til konservativ underkant.
pub const MIN_TERRAIN_FT: f64 = -30.0;
/// Trykhøjdeforskel ved QNH mellem ca. 958 og 1068 hPa (dybe vinterlavtryk i DK/BE).
/// Skal matche FL_MARGIN_FT i pipeline/fetch_openaip.py – CI tjekker det.
pub const FL_MARGIN_FT: f64 = 1500.0;
/// ft pr. hPa nær havoverfladen.
pub const FT_PER_HPA: f64 = 27.3;
pub const STD_HPA: f64 = 1013.25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    #[serde(rename = "ft")]
    Ft,
    #[serde(rename = "m")]
    M,
    #[serde(rename = "FL")]
    Fl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ref {
    #[serde(rename = "GND")]
    Gnd,
    #[serde(rename = "MSL")]
    Msl,
    #[serde(rename = "STD")]
    Std,
    /// Ukendt reference fra kilden. Behandles konservativt som GND (AGL).
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub value: f64,
    pub unit: Unit,
    #[serde(rename = "ref")]
    pub reference: Ref,
}

/// Hvad vi ved om stedet og vejret. `None` = ukendt.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct VertCtx {
    pub terrain_ft: Option<f64>,
    pub qnh_hpa: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Lower,
    Upper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VStatus {
    /// Inde i luftrummet med de bedste kendte værdier.
    Inside,
    /// Kun inde, hvis terræn eller tryk er ugunstigt. Behandl som "inde" i luften.
    Possible,
    Outside,
}

impl Limit {
    fn value_ft(&self) -> f64 {
        match self.unit {
            Unit::Ft => self.value,
            Unit::M => self.value * FT_PER_M,
            Unit::Fl => self.value * 100.0,
        }
    }

    /// Nominel højde i ft AMSL.
    pub fn nominal_ft(&self, ctx: &VertCtx) -> f64 {
        let v = self.value_ft();
        match (self.unit, self.reference) {
            (Unit::Fl, _) | (_, Ref::Std) => v + (ctx.qnh_hpa.unwrap_or(STD_HPA) - STD_HPA) * FT_PER_HPA,
            (_, Ref::Gnd) | (_, Ref::Unknown) => v + ctx.terrain_ft.unwrap_or(0.0),
            (_, Ref::Msl) => v,
        }
    }

    /// Konservativ højde i ft AMSL: underkant så lav som muligt, overkant så høj som muligt.
    pub fn conservative_ft(&self, ctx: &VertCtx, side: Side) -> f64 {
        let v = self.value_ft();
        match (self.unit, self.reference) {
            (Unit::Fl, _) | (_, Ref::Std) => match ctx.qnh_hpa {
                Some(q) => v + (q - STD_HPA) * FT_PER_HPA,
                None => match side {
                    Side::Lower => v - FL_MARGIN_FT,
                    Side::Upper => v + FL_MARGIN_FT,
                },
            },
            (_, Ref::Gnd) | (_, Ref::Unknown) => match ctx.terrain_ft {
                Some(t) => v + t,
                None => match side {
                    Side::Lower => v + MIN_TERRAIN_FT,
                    Side::Upper => v + MAX_TERRAIN_FT,
                },
            },
            (_, Ref::Msl) => v,
        }
    }

    /// Den publicerede tekst, fx "GND", "2500 ft AMSL", "FL055".
    pub fn text(&self) -> String {
        let u = if self.unit == Unit::M { "m" } else { "ft" };
        match (self.unit, self.reference) {
            (Unit::Fl, _) => format!("FL{:03}", self.value.round() as i64),
            (_, Ref::Std) => format!("{} {u} STD", self.value.round() as i64),
            (_, Ref::Gnd) if self.value == 0.0 => "GND".to_string(),
            (_, Ref::Gnd) => format!("{} {u} AGL", self.value.round() as i64),
            (_, Ref::Unknown) => format!("{} {u} (ukendt reference)", self.value.round() as i64),
            (_, Ref::Msl) => format!("{} {u} AMSL", self.value.round() as i64),
        }
    }
}

/// Lodret status for en højde (ft AMSL) mellem to grænser.
pub fn vertical_status(alt_ft: f64, lower: &Limit, upper: &Limit, ctx: &VertCtx) -> VStatus {
    // Ukendt højde (fx manglende GPS-højde) må aldrig give "udenfor".
    if !alt_ft.is_finite() {
        return VStatus::Possible;
    }
    let (lo_n, hi_n) = (lower.nominal_ft(ctx), upper.nominal_ft(ctx));
    if alt_ft >= lo_n && alt_ft <= hi_n {
        return VStatus::Inside;
    }
    let lo_c = lower.conservative_ft(ctx, Side::Lower);
    let hi_c = upper.conservative_ft(ctx, Side::Upper);
    if alt_ft >= lo_c && alt_ft <= hi_c {
        VStatus::Possible
    } else {
        VStatus::Outside
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(value: f64, unit: Unit, r: Ref) -> Limit {
        Limit { value, unit, reference: r }
    }

    #[test]
    fn texts() {
        assert_eq!(l(0.0, Unit::Ft, Ref::Gnd).text(), "GND");
        assert_eq!(l(2500.0, Unit::Ft, Ref::Msl).text(), "2500 ft AMSL");
        assert_eq!(l(1500.0, Unit::Ft, Ref::Gnd).text(), "1500 ft AGL");
        assert_eq!(l(55.0, Unit::Fl, Ref::Std).text(), "FL055");
        assert_eq!(l(5500.0, Unit::Ft, Ref::Std).text(), "5500 ft STD");
    }

    #[test]
    fn deep_low_does_not_hide_fl_base() {
        // QA-fund: base FL045 ved QNH 958 hPa ligger reelt ~2.990 ft. Uden kendt QNH må 3.192 ft ikke give Outside.
        let (lo, hi) = (l(45.0, Unit::Fl, Ref::Std), l(95.0, Unit::Fl, Ref::Std));
        assert_ne!(vertical_status(3192.0, &lo, &hi, &VertCtx::default()), VStatus::Outside);
        let real = VertCtx { qnh_hpa: Some(958.0), terrain_ft: None };
        assert_eq!(vertical_status(3192.0, &lo, &hi, &real), VStatus::Inside);
    }

    #[test]
    fn ft_std_is_pressure_altitude_not_flight_level() {
        let lo = l(5500.0, Unit::Ft, Ref::Std);
        assert!((lo.nominal_ft(&VertCtx::default()) - 5500.0).abs() < 1e-9);
    }

    #[test]
    fn nan_altitude_is_never_outside() {
        let (lo, hi) = (l(0.0, Unit::Ft, Ref::Gnd), l(2500.0, Unit::Ft, Ref::Msl));
        assert_eq!(vertical_status(f64::NAN, &lo, &hi, &VertCtx::default()), VStatus::Possible);
    }

    #[test]
    fn unknown_reference_parses_and_is_conservative() {
        let lim: Limit = serde_json::from_str(r#"{"value":1000,"unit":"ft","ref":"XYZ"}"#).unwrap();
        assert_eq!(lim.reference, Ref::Unknown);
        assert!(lim.conservative_ft(&VertCtx::default(), Side::Upper) >= 1000.0 + MAX_TERRAIN_FT);
    }

    #[test]
    fn ctr_gnd_to_2500_amsl() {
        let (lo, hi, c) = (l(0.0, Unit::Ft, Ref::Gnd), l(2500.0, Unit::Ft, Ref::Msl), VertCtx::default());
        assert_eq!(vertical_status(1500.0, &lo, &hi, &c), VStatus::Inside);
        assert_eq!(vertical_status(2500.0, &lo, &hi, &c), VStatus::Inside);
        assert_eq!(vertical_status(2600.0, &lo, &hi, &c), VStatus::Outside);
    }

    #[test]
    fn fl_lower_limit_depends_on_qnh() {
        // TMA FL025–FL095. Ved 2.300 ft og ukendt QNH: muligvis inde. Ved QNH 1013: udenfor.
        let (lo, hi) = (l(25.0, Unit::Fl, Ref::Std), l(95.0, Unit::Fl, Ref::Std));
        assert_eq!(vertical_status(2300.0, &lo, &hi, &VertCtx::default()), VStatus::Possible);
        let std = VertCtx { qnh_hpa: Some(1013.25), terrain_ft: None };
        // Med kendt QNH er den konservative = den nominelle, så status bliver Outside
        assert_eq!(vertical_status(2300.0, &lo, &hi, &std), VStatus::Outside);
        let lo_c = lo.conservative_ft(&std, Side::Lower);
        assert!((lo_c - 2500.0).abs() < 1e-9);
    }

    #[test]
    fn low_qnh_lowers_flight_levels() {
        let fl = l(35.0, Unit::Fl, Ref::Std);
        let low = VertCtx { qnh_hpa: Some(990.0), terrain_ft: None };
        assert!(fl.nominal_ft(&low) < 3500.0);
    }

    #[test]
    fn agl_upper_with_known_terrain() {
        let (lo, hi) = (l(0.0, Unit::Ft, Ref::Gnd), l(2000.0, Unit::Ft, Ref::Gnd));
        let c = VertCtx { terrain_ft: Some(300.0), qnh_hpa: None };
        assert_eq!(vertical_status(2200.0, &lo, &hi, &c), VStatus::Inside);
        assert_eq!(vertical_status(2400.0, &lo, &hi, &c), VStatus::Outside);
    }
}
