//! Bodyweight and tape measurements.

use crate::units::Units;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Measure {
    Bodyweight,
    Waist,
    Chest,
    Arm,
    Thigh,
}

impl Measure {
    pub const ALL: [Measure; 5] = [
        Measure::Bodyweight,
        Measure::Waist,
        Measure::Chest,
        Measure::Arm,
        Measure::Thigh,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Measure::Bodyweight => "Bodyweight",
            Measure::Waist => "Waist",
            Measure::Chest => "Chest",
            Measure::Arm => "Arm",
            Measure::Thigh => "Thigh",
        }
    }

    pub fn unit(self, units: Units) -> &'static str {
        match self {
            Measure::Bodyweight => units.weight(),
            _ => units.length(),
        }
    }

    /// What to store for a typed value. It is rounded to 0.1 in the
    /// athlete's unit first, so 141 lb reads back as 141.
    pub fn to_stored(self, typed: f32, units: Units) -> f32 {
        let typed = (typed * 10.0).round() / 10.0;
        match self {
            Measure::Bodyweight => units.to_kg(typed),
            _ => units.to_cm(typed),
        }
    }

    /// A stored value in the athlete's unit, to 0.1.
    pub fn from_stored(self, stored: f32, units: Units) -> f32 {
        let value = match self {
            Measure::Bodyweight => units.from_kg(stored),
            _ => units.from_cm(stored),
        };
        (value * 10.0).round() / 10.0
    }

    /// Stored values outside this range are typing mistakes.
    pub fn valid(self, value: f32) -> bool {
        let (lo, hi) = match self {
            Measure::Bodyweight => (20.0, 400.0),
            _ => (10.0, 250.0),
        };
        value.is_finite() && (lo..=hi).contains(&value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyEntry {
    pub id: String,
    pub at_ms: i64,
    pub measure: Measure,
    pub value: f32,
    /// Deleted: kept as a marker so merging doesn't revive it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
}

/// Entries for `measure` still in use, oldest first.
pub fn series(entries: &[BodyEntry], measure: Measure) -> Vec<&BodyEntry> {
    let mut out: Vec<&BodyEntry> = entries
        .iter()
        .filter(|e| e.measure == measure && !e.deleted)
        .collect();
    out.sort_by_key(|e| e.at_ms);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Units::{Imperial, Metric};

    fn entry(id: &str, at_ms: i64, measure: Measure, value: f32) -> BodyEntry {
        BodyEntry {
            id: id.into(),
            at_ms,
            measure,
            value,
            deleted: false,
        }
    }

    #[test]
    fn series_sorts_by_date_and_skips_other_measures_and_deleted_entries() {
        let mut gone = entry("c", 1, Measure::Bodyweight, 90.0);
        gone.deleted = true;
        let all = [
            entry("a", 30, Measure::Bodyweight, 80.0),
            entry("b", 10, Measure::Bodyweight, 81.0),
            entry("w", 20, Measure::Waist, 85.0),
            gone,
        ];
        let ids: Vec<&str> = series(&all, Measure::Bodyweight)
            .iter()
            .map(|e| e.id.as_str())
            .collect();
        assert_eq!(ids, ["b", "a"]);
    }

    #[test]
    fn typing_mistakes_are_caught() {
        assert!(Measure::Bodyweight.valid(80.5));
        assert!(!Measure::Bodyweight.valid(8.0));
        assert!(!Measure::Waist.valid(850.0));
        assert!(!Measure::Arm.valid(f32::NAN));
    }

    #[test]
    fn body_weight_keeps_its_pounds() {
        let m = Measure::Bodyweight;
        for i in 1400..=2000 {
            let v = i as f32 / 10.0;
            assert_eq!(m.from_stored(m.to_stored(v, Imperial), Imperial), v);
        }
        assert_eq!(m.to_stored(80.54, Metric), 80.5);
        assert_eq!(m.from_stored(80.5, Metric), 80.5);
    }

    #[test]
    fn a_waist_keeps_its_inches() {
        let m = Measure::Waist;
        for i in 200..=600 {
            let v = i as f32 / 10.0;
            assert_eq!(m.from_stored(m.to_stored(v, Imperial), Imperial), v);
        }
        assert_eq!((m.unit(Imperial), m.unit(Metric)), ("in", "cm"));
        let m = Measure::Bodyweight;
        assert_eq!((m.unit(Imperial), m.unit(Metric)), ("lb", "kg"));
    }
}
