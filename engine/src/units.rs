//! Kilograms or pounds. Everything stored is in kilograms and centimetres;
//! the rules, the screens and the coach's text use the athlete's unit, so a
//! target is always a weight their gym can load.

use crate::catalog::Load;
use crate::log::fmt_kg;
use crate::plates::{BAR_KG, BAR_LB, PLATES_KG, PLATES_LB};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Units {
    #[default]
    Metric,
    Imperial,
}

const KG_PER_LB: f64 = 0.453_592_37;
const CM_PER_IN: f64 = 2.54;

/// From pounds or inches to what is stored. The rules compare weights with
/// `==`, so the same number must always give the same result: it is rounded
/// to 0.01 first.
fn stored(value: f32, per: f64) -> f32 {
    ((f64::from(value) * 100.0).round() / 100.0 * per) as f32
}

/// The other way, to 0.01.
fn read(stored: f32, per: f64) -> f32 {
    ((f64::from(stored) / per * 100.0).round() / 100.0) as f32
}

impl Units {
    pub const ALL: [Units; 2] = [Units::Metric, Units::Imperial];

    pub fn label(self) -> &'static str {
        match self {
            Units::Metric => "kg, cm",
            Units::Imperial => "lb, in",
        }
    }

    pub fn weight(self) -> &'static str {
        match self {
            Units::Metric => "kg",
            Units::Imperial => "lb",
        }
    }

    pub fn length(self) -> &'static str {
        match self {
            Units::Metric => "cm",
            Units::Imperial => "in",
        }
    }

    /// What the empty bar weighs, in this unit.
    pub fn bar(self) -> f32 {
        match self {
            Units::Metric => BAR_KG,
            Units::Imperial => BAR_LB,
        }
    }

    /// The plates in the gym, heaviest first, in this unit.
    pub fn plates(self) -> &'static [f32] {
        match self {
            Units::Metric => &PLATES_KG,
            Units::Imperial => &PLATES_LB,
        }
    }

    /// Smallest sensible jump for the equipment, in this unit: the smallest
    /// pair of plates on a barbell, the next dumbbell up, or one pin on a
    /// cable or machine stack.
    pub fn step(self, load: Load) -> f32 {
        match (self, load) {
            (Units::Metric, Load::Dumbbell) => 2.0,
            (Units::Metric, _) => 2.5,
            (Units::Imperial, _) => 5.0,
        }
    }

    /// A weight in this unit, as stored.
    pub fn to_kg(self, weight: f32) -> f32 {
        match self {
            Units::Metric => weight,
            Units::Imperial => stored(weight, KG_PER_LB),
        }
    }

    /// A stored weight, in this unit.
    pub fn from_kg(self, kg: f32) -> f32 {
        match self {
            Units::Metric => kg,
            Units::Imperial => read(kg, KG_PER_LB),
        }
    }

    /// A length in this unit, as stored.
    pub fn to_cm(self, length: f32) -> f32 {
        match self {
            Units::Metric => length,
            Units::Imperial => stored(length, CM_PER_IN),
        }
    }

    /// A stored length, in this unit.
    pub fn from_cm(self, cm: f32) -> f32 {
        match self {
            Units::Metric => cm,
            Units::Imperial => read(cm, CM_PER_IN),
        }
    }

    /// Whether a stored weight is a step of this unit's grid: 0.25 kg or
    /// 0.5 lb. Exact, so a weight typed in the other unit doesn't count.
    fn makes(self, kg: f32) -> bool {
        let per_unit = match self {
            Units::Metric => 4.0,
            Units::Imperial => 2.0,
        };
        self.to_kg((self.from_kg(kg) * per_unit).round() / per_unit) == kg
    }

    /// A logged weight in this unit, for setting a target. One logged in the
    /// other unit, before a switch, counts as the nearest the exercise can
    /// load: 60 kg is 130 lb, not 132.3. `step` is in this unit.
    pub fn loadable(self, kg: f32, step: f32) -> f32 {
        self.on_steps(kg, step, f32::round)
    }

    /// The same, but never heavier than what was lifted.
    pub fn loadable_down(self, kg: f32, step: f32) -> f32 {
        self.on_steps(kg, step, f32::floor)
    }

    fn on_steps(self, kg: f32, step: f32, to_whole: fn(f32) -> f32) -> f32 {
        let other = match self {
            Units::Metric => Units::Imperial,
            Units::Imperial => Units::Metric,
        };
        let weight = self.from_kg(kg);
        if kg > 0.0 && other.makes(kg) && !self.makes(kg) {
            (to_whole(weight / step) * step).max(step)
        } else {
            weight
        }
    }

    /// The number for a stored weight: "62.5", or "132.3" in pounds.
    pub fn fmt(self, kg: f32) -> String {
        match self {
            Units::Metric => fmt_kg(kg),
            Units::Imperial => fmt_kg((self.from_kg(kg) * 10.0).round() / 10.0),
        }
    }

    /// The same as a whole number, for estimates and totals.
    pub fn fmt_whole(self, kg: f32) -> String {
        fmt_kg(self.from_kg(kg).round())
    }

    /// "62.5 kg" or "135 lb" for a stored weight.
    pub fn text(self, kg: f32) -> String {
        format!("{} {}", self.fmt(kg), self.weight())
    }
}

#[cfg(test)]
mod tests {
    use super::Units::{Imperial, Metric};

    #[test]
    fn pounds_come_back_exactly() {
        for i in 1..=8000 {
            let v = i as f32 / 4.0;
            assert_eq!(Imperial.from_kg(Imperial.to_kg(v)), v);
        }
    }

    #[test]
    fn kilograms_pass_through() {
        assert_eq!(Metric.to_kg(61.37), 61.37);
        assert_eq!(Metric.from_kg(61.37), 61.37);
        assert_eq!(Metric.to_cm(84.0), 84.0);
    }

    #[test]
    fn numbers_read_in_the_unit() {
        assert_eq!(Imperial.text(60.0), "132.3 lb");
        assert_eq!(Imperial.text(Imperial.to_kg(135.0)), "135 lb");
        assert_eq!(Imperial.fmt_whole(100.0), "220");
        assert_eq!(Metric.text(62.5), "62.5 kg");
        assert_eq!(Metric.fmt_whole(82.6), "83");
    }

    #[test]
    fn lengths_come_back_exactly() {
        for i in 40..=1000 {
            let v = i as f32 / 10.0;
            assert_eq!(Imperial.from_cm(Imperial.to_cm(v)), v);
        }
    }
}
