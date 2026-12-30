//! Training blocks: a few weeks of building, then an easier deload week.
//!
//! Strength and physique athletes deload about every 5.6 weeks, for about a
//! week. They keep the same training days but do fewer sets and reps, lift
//! lighter and stop further from failure (Rogerson et al. 2024).

use crate::program::PlannedExercise;
use crate::progression::{increment_kg, lightest_from};

/// Block lengths on offer, deload week included.
pub const BLOCK_WEEKS: [u8; 5] = [4, 5, 6, 7, 8];
pub const DEFAULT_BLOCK_WEEKS: u8 = 6;

/// Share of the usual load lifted in a deload week.
pub const DELOAD_LOAD: f32 = 0.9;
/// Extra reps in reserve in a deload week.
pub const DELOAD_RIR: u8 = 2;

pub const DELOAD_ADVICE: &str = "Deload week: half the sets, about 10% lighter, and 2 more reps in reserve. The fatigue drops, so the next block starts fresh.";

/// A planned exercise as done in a deload week: half the sets, rounded up,
/// and more reps in reserve.
pub fn deload_dose(pe: &PlannedExercise) -> PlannedExercise {
    PlannedExercise {
        sets: pe.sets.div_ceil(2),
        rir_min: pe.rir_min + DELOAD_RIR,
        rir_max: pe.rir_max + DELOAD_RIR,
        ..pe.clone()
    }
}

/// The deload weight: about 10% lighter, rounded down to a load that exists,
/// and never under the empty bar or the lightest step.
pub fn deload_kg(kg: f32, exercise_id: &str) -> f32 {
    let step = increment_kg(exercise_id);
    (((kg * DELOAD_LOAD) / step).floor() * step)
        .max(lightest_from(exercise_id, kg))
        .min(kg)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockWeek {
    /// 1-based.
    pub week: u8,
    pub weeks: u8,
}

impl BlockWeek {
    /// The last week of each block is the deload.
    pub fn deload(self) -> bool {
        self.week == self.weeks
    }
}

/// Where `this_week` falls in blocks that began on `start_week` (week
/// numbers count Mondays). Blocks repeat: the week after a deload is week 1.
/// `None` for a plan made before blocks existed.
pub fn block_week(start_week: i64, this_week: i64, weeks: u8) -> Option<BlockWeek> {
    if start_week == 0 {
        return None;
    }
    let weeks = weeks.clamp(BLOCK_WEEKS[0], BLOCK_WEEKS[BLOCK_WEEKS.len() - 1]);
    let n = (this_week - start_week).rem_euclid(i64::from(weeks));
    Some(BlockWeek {
        week: n as u8 + 1,
        weeks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_count_up_to_the_deload_then_start_again() {
        let weeks: Vec<(u8, bool)> = (100..108)
            .map(|w| {
                let b = block_week(100, w, 6).unwrap();
                (b.week, b.deload())
            })
            .collect();
        assert_eq!(
            weeks,
            [
                (1, false),
                (2, false),
                (3, false),
                (4, false),
                (5, false),
                (6, true),
                (1, false),
                (2, false)
            ]
        );
    }

    #[test]
    fn a_deload_stays_on_a_load_that_exists() {
        assert_eq!(deload_kg(60.0, "bench-press"), 52.5);
        // Never under the empty bar, unless the bar was lighter already.
        assert_eq!(deload_kg(20.0, "bench-press"), 20.0);
        assert_eq!(deload_kg(22.5, "bench-press"), 20.0);
        assert_eq!(deload_kg(15.0, "barbell-curl"), 12.5);
        // The lightest dumbbell stays: 0 would read as bodyweight.
        assert_eq!(deload_kg(2.0, "db-curl"), 2.0);
        assert_eq!(deload_kg(0.0, "push-up"), 0.0);
    }

    #[test]
    fn odd_lengths_are_clamped_and_old_plans_have_no_block() {
        assert_eq!(block_week(100, 100, 0).unwrap().weeks, 4);
        assert_eq!(block_week(100, 100, 20).unwrap().weeks, 8);
        assert_eq!(block_week(0, 2900, 6), None);
        // A clock set back before the block began still gives a valid week.
        assert_eq!(block_week(100, 99, 6).unwrap().week, 6);
    }
}
