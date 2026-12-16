//! Auto progression: the weight and reps to aim for next time on each
//! exercise, from what was lifted before.
//!
//! Double progression steered by reps in reserve: add reps inside the planned
//! range, add load once every set reaches the top of the range with reps to
//! spare, and back off when the bottom of the range is missed twice in a row.

use crate::catalog::{Equipment, exercise};
use crate::log::{SetLog, WorkoutLog, fmt_kg};
use crate::program::PlannedExercise;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Never done before: find a starting weight.
    Start,
    /// Every set reached the top of the range with reps to spare.
    AddWeight,
    /// Inside the range: same weight, one more rep.
    AddReps,
    /// Reached the top of the range, but closer to failure than planned.
    Hold,
    /// Missed the bottom of the range once: same weight again.
    Repeat,
    /// Missed the bottom of the range twice in a row at the same weight.
    Reduce,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// 0 for bodyweight work or a first attempt.
    pub weight_kg: f32,
    /// Reps to aim for on each set.
    pub reps: u8,
    pub step: Step,
}

/// Smallest sensible jump for the equipment: a pair of 1.25 kg plates on a
/// barbell, the next dumbbell up, or one pin on a cable or machine stack.
pub fn increment_kg(exercise_id: &str) -> f32 {
    match exercise(exercise_id).map(|e| e.equipment) {
        Some(eq) if eq.contains(&Equipment::Dumbbell) && !eq.contains(&Equipment::Barbell) => 2.0,
        _ => 2.5,
    }
}

/// Completed working sets for this exercise in the most recent workouts,
/// newest first. Warm-ups, drop sets and deload weeks are left out: they are
/// meant to be lighter, so they say nothing about the working weight.
fn recent_sets(history: &[WorkoutLog], exercise_id: &str) -> Vec<Vec<SetLog>> {
    history
        .iter()
        .rev()
        .filter(|w| !w.deload)
        .filter_map(|w| {
            w.exercises
                .iter()
                .find(|e| e.planned.exercise_id == exercise_id)
        })
        .map(|e| {
            e.sets
                .iter()
                .filter(|s| s.working())
                .cloned()
                .collect::<Vec<_>>()
        })
        .filter(|sets| !sets.is_empty())
        .take(2)
        .collect()
}

/// What to aim for next time on `planned`, given the workout history.
pub fn next_target(planned: &PlannedExercise, history: &[WorkoutLog]) -> Target {
    let recent = recent_sets(history, &planned.exercise_id);
    let Some(last) = recent.first() else {
        return Target {
            weight_kg: 0.0,
            reps: planned.rep_min,
            step: Step::Start,
        };
    };
    // The first set shows the working weight and the freshest effort.
    let weight = last[0].weight_kg;
    let first_reps = last[0].reps;
    if weight <= 0.0 {
        // Bodyweight: the reps are the only dial.
        return Target {
            weight_kg: 0.0,
            reps: first_reps.saturating_add(1),
            step: Step::AddReps,
        };
    }

    let topped = last.iter().all(|s| s.reps >= planned.rep_max);
    let spare = last
        .iter()
        .all(|s| s.rir.is_none_or(|r| r >= planned.rir_min));
    let short = |sets: &[SetLog]| sets[0].reps < planned.rep_min;
    let inc = increment_kg(&planned.exercise_id);

    let (weight_kg, reps, step) = if topped && spare {
        (weight + inc, planned.rep_min, Step::AddWeight)
    } else if topped {
        (weight, planned.rep_max, Step::Hold)
    } else if short(last) {
        let twice = recent
            .get(1)
            .is_some_and(|before| short(before) && before[0].weight_kg == weight);
        if twice {
            // About 10% lighter, to the nearest weight the equipment can make.
            let lighter = ((weight * 0.9) / inc).round() * inc;
            (lighter.max(inc), planned.rep_min, Step::Reduce)
        } else {
            (weight, planned.rep_min, Step::Repeat)
        }
    } else {
        (weight, (first_reps + 1).min(planned.rep_max), Step::AddReps)
    };
    Target {
        weight_kg,
        reps,
        step,
    }
}

impl Target {
    /// One line for the workout screen, saying what to do and why.
    pub fn describe(&self, planned: &PlannedExercise) -> String {
        let goal = format!("{} kg × {}", fmt_kg(self.weight_kg), self.reps);
        match self.step {
            Step::Start => format!(
                "First time: pick a weight you can lift {}–{} times with {}–{} reps left in reserve.",
                planned.rep_min, planned.rep_max, planned.rir_min, planned.rir_max
            ),
            Step::AddReps if self.weight_kg <= 0.0 => {
                format!("Target: {} reps, one more than last time.", self.reps)
            }
            Step::AddWeight => format!(
                "Target: {goal}. Up {} kg: every set reached {} last time.",
                fmt_kg(increment_kg(&planned.exercise_id)),
                planned.rep_max
            ),
            Step::AddReps => format!("Target: {goal}, one more rep than last time."),
            Step::Hold => format!(
                "Target: {goal} again. Last time took more effort than planned, so hold the weight."
            ),
            Step::Repeat => format!(
                "Target: {goal}. Same weight: last time fell short of {}.",
                planned.rep_min
            ),
            Step::Reduce => format!(
                "Target: {goal}. About 10% lighter after falling short of {} twice in a row.",
                planned.rep_min
            ),
        }
    }

    /// Why this target, without repeating the weight and reps the workout
    /// screen already shows.
    pub fn reason(&self, planned: &PlannedExercise) -> String {
        match self.step {
            Step::Start => format!(
                "First time: pick a weight you can lift {}–{} times.",
                planned.rep_min, planned.rep_max
            ),
            Step::AddWeight => format!(
                "Up {} kg: every set reached {} last time.",
                fmt_kg(increment_kg(&planned.exercise_id)),
                planned.rep_max
            ),
            Step::AddReps => "One more rep than last time.".to_string(),
            Step::Hold => "Same weight: last time was harder than planned.".to_string(),
            Step::Repeat => format!("Same weight: last time fell short of {}.", planned.rep_min),
            Step::Reduce => format!(
                "About 10% lighter after falling short of {} twice in a row.",
                planned.rep_min
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::{ExerciseLog, SetKind};

    fn planned(id: &str) -> PlannedExercise {
        PlannedExercise {
            exercise_id: id.into(),
            sets: 3,
            rep_min: 6,
            rep_max: 10,
            rir_min: 1,
            rir_max: 3,
            rest_s: 120,
        }
    }

    fn session(id: &str, sets: &[(f32, u8, Option<u8>)]) -> WorkoutLog {
        WorkoutLog {
            started_ms: 0,
            session_index: 0,
            session_name: "Upper A".into(),
            exercises: vec![ExerciseLog {
                planned: planned(id),
                sets: sets
                    .iter()
                    .map(|&(weight_kg, reps, rir)| SetLog {
                        weight_kg,
                        reps,
                        rir,
                        done: true,
                        ..SetLog::default()
                    })
                    .collect(),
                note: String::new(),
                swapped_from: None,
            }],
            readiness: None,
            deload: false,
            edited_ms: 0,
            warmed_up: false,
            ended_ms: 0,
        }
    }

    fn target(history: &[WorkoutLog]) -> Target {
        next_target(&planned("bench-press"), history)
    }

    #[test]
    fn first_time_starts_from_the_bottom_of_the_range() {
        let t = target(&[]);
        assert_eq!(
            t,
            Target {
                weight_kg: 0.0,
                reps: 6,
                step: Step::Start
            }
        );
        assert!(
            t.describe(&planned("bench-press"))
                .contains("6–10 times with 1–3 reps")
        );
    }

    #[test]
    fn top_of_the_range_with_reps_to_spare_adds_weight() {
        let h = [session(
            "bench-press",
            &[(60.0, 10, Some(2)), (60.0, 10, Some(1)), (60.0, 10, None)],
        )];
        let t = target(&h);
        assert_eq!(
            t,
            Target {
                weight_kg: 62.5,
                reps: 6,
                step: Step::AddWeight
            }
        );
        assert_eq!(
            t.describe(&planned("bench-press")),
            "Target: 62.5 kg × 6. Up 2.5 kg: every set reached 10 last time."
        );
        assert_eq!(
            t.reason(&planned("bench-press")),
            "Up 2.5 kg: every set reached 10 last time."
        );
    }

    #[test]
    fn the_reason_never_repeats_the_target() {
        let p = planned("bench-press");
        for step in [
            Step::Start,
            Step::AddWeight,
            Step::AddReps,
            Step::Hold,
            Step::Repeat,
            Step::Reduce,
        ] {
            let t = Target {
                weight_kg: 62.5,
                reps: 9,
                step,
            };
            let why = t.reason(&p);
            assert!(!why.contains("62.5") && !why.contains("× 9"), "{why}");
        }
    }

    #[test]
    fn dumbbells_go_up_by_the_next_dumbbell() {
        let p = planned("db-bench-press");
        let h = [session("db-bench-press", &[(24.0, 10, Some(2)); 3])];
        assert_eq!(next_target(&p, &h).weight_kg, 26.0);
    }

    #[test]
    fn top_of_the_range_too_close_to_failure_holds() {
        let h = [session(
            "bench-press",
            &[(60.0, 10, Some(1)), (60.0, 10, Some(0))],
        )];
        assert_eq!(
            target(&h),
            Target {
                weight_kg: 60.0,
                reps: 10,
                step: Step::Hold
            }
        );
    }

    #[test]
    fn inside_the_range_adds_a_rep() {
        let h = [session(
            "bench-press",
            &[(60.0, 8, Some(2)), (60.0, 7, Some(1))],
        )];
        assert_eq!(
            target(&h),
            Target {
                weight_kg: 60.0,
                reps: 9,
                step: Step::AddReps
            }
        );
        // Never aims past the top of the range.
        let h = [session(
            "bench-press",
            &[(60.0, 10, Some(2)), (60.0, 8, Some(1))],
        )];
        assert_eq!(target(&h).reps, 10);
    }

    #[test]
    fn one_short_session_repeats_two_reduce() {
        let short = session("bench-press", &[(80.0, 4, Some(0)), (80.0, 4, Some(0))]);
        assert_eq!(
            target(std::slice::from_ref(&short)),
            Target {
                weight_kg: 80.0,
                reps: 6,
                step: Step::Repeat
            }
        );
        let t = target(&[short.clone(), short.clone()]);
        assert_eq!(
            t,
            Target {
                weight_kg: 72.5,
                reps: 6,
                step: Step::Reduce
            }
        );
        // Short twice, but at different weights: the lighter attempt gets another go.
        let lighter = session("bench-press", &[(75.0, 5, Some(0))]);
        assert_eq!(target(&[short, lighter]).step, Step::Repeat);
    }

    #[test]
    fn bodyweight_work_adds_reps() {
        let h = [session("push-up", &[(0.0, 15, None), (0.0, 12, None)])];
        let t = next_target(&planned("push-up"), &h);
        assert_eq!(
            t,
            Target {
                weight_kg: 0.0,
                reps: 16,
                step: Step::AddReps
            }
        );
        assert_eq!(
            t.describe(&planned("push-up")),
            "Target: 16 reps, one more than last time."
        );
    }

    #[test]
    fn only_the_latest_sessions_of_that_exercise_count() {
        let h = [
            session("bench-press", &[(50.0, 10, Some(2))]),
            session("back-squat", &[(100.0, 5, Some(1))]),
            session("bench-press", &[(55.0, 7, Some(2))]),
        ];
        assert_eq!(
            target(&h),
            Target {
                weight_kg: 55.0,
                reps: 8,
                step: Step::AddReps
            }
        );
    }

    #[test]
    fn warmups_and_drop_sets_do_not_steer_progression() {
        let mut w = session(
            "bench-press",
            &[
                (40.0, 10, None),
                (60.0, 10, Some(2)),
                (60.0, 10, Some(2)),
                (45.0, 6, Some(0)),
            ],
        );
        w.exercises[0].sets[0].kind = SetKind::Warmup;
        w.exercises[0].sets[3].kind = SetKind::Drop;
        let t = target(&[w]);
        assert_eq!((t.weight_kg, t.step), (62.5, Step::AddWeight));
    }
}
