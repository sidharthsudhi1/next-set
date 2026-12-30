//! Strength standards, for a first guess at the weight on an exercise never
//! done before.
//!
//! Each row is Strength Level's "Beginner" one-rep max: stronger than 5% of
//! lifters, after about a month of practice on the lift. It is given for men
//! at 60 and 100 kg bodyweight and for women at 50 and 80 kg. The straight
//! line through those two points stays within a few kg of the full tables,
//! so the app reads it off the line, inside the bodyweights the tables cover.
//! Dumbbell rows are per dumbbell; barbell rows include the bar.
//!
//! Past 40, the tables fall the same way with age for every lift and for both
//! sexes, so one age factor covers them all.
//!
//! Source: strengthlevel.com/strength-standards, kg tables, read 2026-12-17.
//! The Dumbbell Hip Thrust has no table there, so it has no row.

use crate::units::Units;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sex {
    Male,
    Female,
}

impl Sex {
    pub const ALL: [Sex; 2] = [Sex::Male, Sex::Female];

    pub fn name(self) -> &'static str {
        match self {
            Sex::Male => "Male",
            Sex::Female => "Female",
        }
    }
}

/// What the app knows about the athlete, for a first guess at a weight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Athlete {
    /// The latest weigh-in.
    pub bodyweight_kg: Option<f32>,
    pub sex: Option<Sex>,
    pub age: Option<u8>,
    /// The unit targets are planned in.
    pub units: Units,
}

/// Beginner one-rep max in kg: men at 60 and 100 kg bodyweight, women at
/// 50 and 80 kg.
#[rustfmt::skip] // One exercise per line reads like a table.
const BEGINNER: &[(&str, [u16; 2], [u16; 2])] = &[
    ("back-squat", [49, 98], [26, 42]),
    ("leg-press", [71, 144], [39, 67]),
    ("hack-squat", [41, 84], [19, 32]),
    ("bulgarian-split-squat", [8, 18], [6, 9]),
    ("goblet-squat", [11, 19], [9, 11]),
    ("romanian-deadlift", [43, 85], [27, 37]),
    ("db-romanian-deadlift", [12, 25], [9, 12]),
    ("deadlift", [61, 114], [34, 52]),
    ("hip-thrust", [32, 80], [30, 43]),
    ("cable-pull-through", [9, 21], [8, 12]),
    ("seated-leg-curl", [29, 48], [17, 23]),
    ("lying-leg-curl", [21, 39], [13, 19]),
    ("leg-extension", [36, 58], [19, 27]),
    ("bench-press", [37, 73], [14, 26]),
    ("incline-db-press", [14, 28], [6, 10]),
    ("machine-chest-press", [27, 50], [9, 14]),
    ("db-bench-press", [13, 25], [5, 9]),
    ("cable-fly", [4, 13], [2, 5]),
    ("pec-deck", [29, 55], [10, 18]),
    ("db-fly", [5, 11], [3, 5]),
    ("overhead-press", [21, 44], [10, 17]),
    ("db-shoulder-press", [10, 20], [5, 8]),
    ("machine-shoulder-press", [17, 41], [6, 10]),
    ("lat-pulldown", [35, 57], [20, 27]),
    ("seated-cable-row", [33, 59], [18, 26]),
    ("chest-supported-row", [9, 20], [6, 9]),
    ("barbell-row", [31, 63], [15, 23]),
    ("one-arm-db-row", [12, 26], [8, 11]),
    ("db-lateral-raise", [3, 7], [3, 4]),
    ("cable-lateral-raise", [2, 4], [2, 3]),
    ("machine-lateral-raise", [15, 35], [6, 11]),
    ("reverse-pec-deck", [19, 39], [9, 13]),
    ("face-pull", [10, 21], [9, 14]),
    ("db-rear-delt-fly", [2, 5], [2, 3]),
    ("db-curl", [6, 11], [3, 5]),
    ("cable-curl", [13, 25], [6, 10]),
    ("incline-db-curl", [7, 12], [4, 6]),
    ("barbell-curl", [15, 28], [6, 11]),
    ("overhead-cable-extension", [8, 21], [4, 8]),
    ("cable-pushdown", [14, 29], [7, 12]),
    ("db-overhead-extension", [3, 9], [3, 4]),
    ("standing-calf-raise", [31, 65], [16, 30]),
    ("leg-press-calf-raise", [51, 115], [31, 54]),
    ("db-calf-raise", [5, 14], [4, 7]),
    ("cable-crunch", [19, 32], [13, 19]),
];

/// Share of the standard at each age, from the by-age tables: level from
/// 25 to 40, lower for teenagers and past 40.
const AGE: &[(u8, f32)] = &[
    (15, 0.855),
    (20, 0.975),
    (25, 1.0),
    (40, 1.0),
    (45, 0.945),
    (50, 0.885),
    (55, 0.815),
    (60, 0.745),
    (65, 0.67),
    (70, 0.605),
    (75, 0.545),
    (80, 0.485),
    (85, 0.44),
    (90, 0.39),
];

/// Share of the 25-to-40 standard at `age`, read between the table's ages.
pub fn age_factor(age: u8) -> f32 {
    let (first, last) = (AGE[0], AGE[AGE.len() - 1]);
    if age <= first.0 {
        return first.1;
    }
    AGE.windows(2).find(|w| age <= w[1].0).map_or(last.1, |w| {
        let ((a0, f0), (a1, f1)) = (w[0], w[1]);
        f0 + (f1 - f0) * f32::from(age - a0) / f32::from(a1 - a0)
    })
}

/// Reads the line through two table points, inside the bodyweights the
/// table covers: men 50 to 140 kg, women 40 to 120 kg.
fn on_line(sex: Sex, [lo, hi]: [u16; 2], bodyweight_kg: f32) -> f32 {
    let (at_lo, at_hi, min, max) = match sex {
        Sex::Male => (60.0, 100.0, 50.0, 140.0),
        Sex::Female => (50.0, 80.0, 40.0, 120.0),
    };
    let (lo, hi) = (f32::from(lo), f32::from(hi));
    let bw = bodyweight_kg.clamp(min, max);
    lo + (hi - lo) * (bw - at_lo) / (at_hi - at_lo)
}

/// The Beginner one-rep max for `exercise_id`, in kg. Without a sex, the
/// middle of the two. `None` for an exercise without a standard.
pub fn beginner_max(
    exercise_id: &str,
    sex: Option<Sex>,
    bodyweight_kg: f32,
    age: Option<u8>,
) -> Option<f32> {
    let (_, men, women) = BEGINNER.iter().find(|(id, _, _)| *id == exercise_id)?;
    let max = match sex {
        Some(Sex::Male) => on_line(Sex::Male, *men, bodyweight_kg),
        Some(Sex::Female) => on_line(Sex::Female, *women, bodyweight_kg),
        None => {
            (on_line(Sex::Male, *men, bodyweight_kg) + on_line(Sex::Female, *women, bodyweight_kg))
                / 2.0
        }
    };
    Some(max * age.map_or(1.0, age_factor))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{CATALOG, Load, exercise};

    fn near(got: Option<f32>, want: f32, within: f32) {
        let got = got.expect("has a standard");
        assert!(
            (got - want).abs() <= within,
            "{got} is not {want} ± {within}"
        );
    }

    #[test]
    fn every_loaded_exercise_has_a_standard_but_the_dumbbell_hip_thrust() {
        for (id, _, _) in BEGINNER {
            assert!(exercise(id).is_some(), "{id} is not in the catalogue");
        }
        for e in CATALOG {
            let has = BEGINNER.iter().any(|(id, _, _)| *id == e.id);
            let loaded = e.load() != Load::Bodyweight;
            assert_eq!(has, loaded && e.id != "db-hip-thrust", "{}", e.id);
        }
    }

    #[test]
    fn the_line_matches_the_tables_it_was_read_from() {
        // Bench press: men 56 kg at 80 kg bodyweight, 104 at 140; women 19 at 60.
        near(
            beginner_max("bench-press", Some(Sex::Male), 80.0, None),
            56.0,
            1.5,
        );
        near(
            beginner_max("bench-press", Some(Sex::Male), 140.0, None),
            104.0,
            5.5,
        );
        near(
            beginner_max("bench-press", Some(Sex::Female), 60.0, None),
            19.0,
            1.5,
        );
        // Squat: men 75 at 80 kg, women 32 at 60 kg.
        near(
            beginner_max("back-squat", Some(Sex::Male), 80.0, None),
            75.0,
            2.0,
        );
        near(
            beginner_max("back-squat", Some(Sex::Female), 60.0, None),
            32.0,
            1.0,
        );
    }

    #[test]
    fn bodyweights_outside_the_tables_read_the_nearest_end() {
        let light = beginner_max("cable-fly", Some(Sex::Male), 30.0, None);
        assert_eq!(
            light,
            beginner_max("cable-fly", Some(Sex::Male), 50.0, None)
        );
        assert!(light.unwrap() > 0.0);
        let heavy = beginner_max("bench-press", Some(Sex::Female), 200.0, None);
        assert_eq!(
            heavy,
            beginner_max("bench-press", Some(Sex::Female), 120.0, None)
        );
    }

    #[test]
    fn without_a_sex_the_middle_of_the_two() {
        let m = beginner_max("deadlift", Some(Sex::Male), 70.0, None).unwrap();
        let f = beginner_max("deadlift", Some(Sex::Female), 70.0, None).unwrap();
        near(
            beginner_max("deadlift", None, 70.0, None),
            (m + f) / 2.0,
            0.01,
        );
    }

    #[test]
    fn strength_falls_past_40_and_is_lower_in_the_teens() {
        assert_eq!(age_factor(30), 1.0);
        assert_eq!(age_factor(40), 1.0);
        assert_eq!(age_factor(50), 0.885);
        assert!((age_factor(52) - 0.857).abs() < 0.001);
        assert_eq!(age_factor(12), 0.855);
        assert_eq!(age_factor(99), 0.39);
        let at = |age| beginner_max("bench-press", Some(Sex::Male), 80.0, Some(age)).unwrap();
        near(Some(at(60)), at(30) * 0.745, 0.01);
    }

    #[test]
    fn no_standard_no_guess() {
        assert_eq!(
            beginner_max("db-hip-thrust", Some(Sex::Male), 80.0, None),
            None
        );
        assert_eq!(beginner_max("push-up", Some(Sex::Male), 80.0, None), None);
    }
}
