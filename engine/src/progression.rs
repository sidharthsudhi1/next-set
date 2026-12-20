//! Auto progression: the weight and reps to aim for next time on each
//! exercise, from what was lifted before.
//!
//! Double progression steered by reps in reserve: add reps inside the planned
//! range, add load once every set reaches the top of the range with reps to
//! spare (two steps when every set had the most planned), and back off when
//! the bottom of the range is missed twice in a row.
//! The first time on an exercise, a guess from a similar lift or from the
//! strength standards for the athlete's build.

use crate::catalog::{Exercise, Load, exercise};
use crate::log::{SetLog, WorkoutLog, e1rm, fmt_kg};
use crate::program::PlannedExercise;
use crate::standards::{Athlete, Sex, beginner_max};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Never done before, and nothing to guess a weight from.
    Start,
    /// Never done before: a first guess at the weight.
    Estimate(Basis),
    /// Every set reached the top of the range with reps to spare.
    AddWeight,
    /// Inside the range: same weight, one more rep.
    AddReps,
    /// Reached the top of the range, but the first set was closer to failure
    /// than planned.
    Hold,
    /// Missed the bottom of the range once: same weight again.
    Repeat,
    /// Missed the bottom of the range twice in a row at the same weight.
    Reduce,
    /// Below a weight lifted in the last 16 weeks: about 5% heavier, up to it.
    Climb,
    /// Every set reached the top of the range with the most reps in reserve
    /// planned: two load steps, when that is at most 10% heavier.
    Jump,
    /// Back after `weeks` without this exercise: the last weight and reps
    /// after 2 to 4 weeks, then `lighter_pct` lighter.
    Comeback { weeks: u8, lighter_pct: u8 },
    /// The first set after a comeback or climb was harder than planned: the
    /// rest lighter, by about 10% at most.
    Lighter,
    /// The first set after a comeback or climb was easier than planned: the
    /// rest heavier, by about 10% at most.
    Heavier,
}

/// What a first guess at a weight came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    /// The closest lift already logged, by its catalogue id.
    Lift(&'static str),
    /// Strength standards for the athlete's bodyweight and sex, and age if known.
    Body { age: bool },
}

impl Step {
    /// The exercise has never been done before.
    pub fn first_time(self) -> bool {
        matches!(self, Step::Start | Step::Estimate(_))
    }
}

impl Basis {
    /// "Bench Press", or "bodyweight, sex and age".
    fn source(self) -> &'static str {
        match self {
            Basis::Lift(id) => exercise(id).map_or(id, |e| e.name),
            Basis::Body { age: true } => "bodyweight, sex and age",
            Basis::Body { age: false } => "bodyweight and sex",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// 0 for bodyweight work, or a first attempt with nothing to guess from.
    pub weight_kg: f32,
    /// Reps to aim for on each set.
    pub reps: u8,
    pub step: Step,
}

/// Smallest sensible jump for the equipment: a pair of 1.25 kg plates on a
/// barbell, the next dumbbell up, or one pin on a cable or machine stack.
pub fn increment_kg(exercise_id: &str) -> f32 {
    match exercise(exercise_id).map(Exercise::load) {
        Some(Load::Dumbbell) => 2.0,
        _ => 2.5,
    }
}

/// What the empty bar weighs.
const BAR_KG: f32 = 20.0;

/// The lightest load the equipment makes: the empty bar, or one step.
fn lightest_kg(ex: &Exercise) -> f32 {
    if ex.load() == Load::Barbell {
        BAR_KG
    } else {
        increment_kg(ex.id)
    }
}

/// Each loaded lift in the history with how many times its standard the
/// athlete lifts: the best working set of its latest workout, deloads left
/// out. Reps in reserve not noted count as none, to stay on the safe side.
fn strength_by_lift(
    history: &[WorkoutLog],
    standard: &dyn Fn(&str) -> Option<f32>,
) -> Vec<(&'static Exercise, f32)> {
    let mut out: Vec<(&'static Exercise, f32)> = Vec::new();
    let logged = history
        .iter()
        .rev()
        .filter(|w| !w.deload)
        .flat_map(|w| &w.exercises);
    for e in logged {
        let Some(ex) = exercise(&e.planned.exercise_id) else {
            continue;
        };
        if out.iter().any(|(seen, _)| seen.id == ex.id) {
            continue;
        }
        let best = e
            .sets
            .iter()
            .filter(|s| s.working())
            .map(e1rm)
            .fold(0.0, f32::max);
        if let Some(std) = standard(ex.id).filter(|_| best > 0.0) {
            out.push((ex, best / std));
        }
    }
    out
}

/// A first guess at the weight for an exercise never done before. It comes
/// from the closest lift already logged (same movement, else same main
/// muscle), scaled by the standards for the two lifts. Strength carries over
/// loosely between muscles and a new movement takes practice, so without a
/// lift alike it comes from the standard for the athlete's bodyweight and
/// sex. The weight suits the top of the rep range with the most reps in
/// reserve, the light end of the plan, because a guess can be off.
fn first_guess(
    planned: &PlannedExercise,
    history: &[WorkoutLog],
    athlete: &Athlete,
) -> Option<Target> {
    let ex = exercise(&planned.exercise_id)?;
    // Between two lifts bodyweight barely matters, so without a weigh-in
    // a typical one does.
    let bodyweight = athlete.bodyweight_kg.unwrap_or(match athlete.sex {
        Some(Sex::Male) => 80.0,
        Some(Sex::Female) => 60.0,
        None => 70.0,
    });
    let standard = |id: &str| beginner_max(id, athlete.sex, bodyweight, athlete.age);
    let own = standard(ex.id)?;
    let logged = strength_by_lift(history, &standard);
    let alike: [&dyn Fn(&Exercise) -> bool; 2] =
        [&|e| e.pattern == ex.pattern, &|e| e.primary == ex.primary];
    let (max, basis) = alike
        .iter()
        .find_map(|alike| {
            let mut close: Vec<_> = logged.iter().filter(|(e, _)| alike(e)).collect();
            close.sort_by(|a, b| a.1.total_cmp(&b.1));
            // The lower middle: when two lifts disagree, the careful guess.
            let (e, times) = close.get(close.len().saturating_sub(1) / 2)?;
            Some((own * times, Basis::Lift(e.id)))
        })
        .or_else(|| {
            (athlete.bodyweight_kg.is_some() && athlete.sex.is_some()).then_some((
                own,
                Basis::Body {
                    age: athlete.age.is_some(),
                },
            ))
        })?;
    let step = increment_kg(ex.id);
    // Epley the other way round: the weight that allows this many reps.
    let reps_to_failure = planned.rep_max.saturating_add(planned.rir_max);
    let kg = max / (1.0 + f32::from(reps_to_failure) / 30.0);
    Some(Target {
        weight_kg: ((kg / step).floor() * step).max(lightest_kg(ex)),
        reps: planned.rep_max,
        step: Step::Estimate(basis),
    })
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

/// How far back a weight counts as one to climb back to.
const CLIMB_WEEKS: i64 = 16;

/// The heaviest weight lifted for at least `rep_min` reps on every set at it,
/// in the 16 weeks up to the latest session of the exercise. Deloads are left
/// out, as in `recent_sets`.
fn recent_best(history: &[WorkoutLog], planned: &PlannedExercise) -> f32 {
    let sessions: Vec<(i64, Vec<SetLog>)> = history
        .iter()
        .filter(|w| !w.deload)
        .filter_map(|w| {
            let e = w
                .exercises
                .iter()
                .find(|e| e.planned.exercise_id == planned.exercise_id)?;
            let sets: Vec<SetLog> = e.sets.iter().filter(|s| s.working()).cloned().collect();
            (!sets.is_empty()).then_some((w.started_ms, sets))
        })
        .collect();
    let Some(latest) = sessions.iter().map(|(ms, _)| *ms).max() else {
        return 0.0;
    };
    let window = CLIMB_WEEKS * 7 * 24 * 60 * 60 * 1000;
    sessions
        .iter()
        .filter(|(ms, _)| latest - ms <= window)
        .filter_map(|(_, sets)| {
            let (kg, top) = top_sets(sets);
            top.iter().all(|s| s.reps >= planned.rep_min).then_some(kg)
        })
        .fold(0.0, f32::max)
}

/// The target after a break from this exercise, deloads included, or `None`
/// under 2 weeks. Strength holds for about 3 weeks, then fades: 1.5% a week,
/// 2.25% from 65, at most 35%.
fn comeback(
    planned: &PlannedExercise,
    history: &[WorkoutLog],
    athlete: &Athlete,
    now_ms: i64,
    weight: f32,
    first_reps: u8,
) -> Option<Target> {
    let last_ms = history
        .iter()
        .filter(|w| {
            w.exercises.iter().any(|e| {
                e.planned.exercise_id == planned.exercise_id && e.sets.iter().any(SetLog::working)
            })
        })
        .map(|w| w.started_ms)
        .max()?;
    let weeks = (now_ms - last_ms) as f32 / (7.0 * 24.0 * 60.0 * 60.0 * 1000.0);
    if weeks < 2.0 {
        return None;
    }
    let weight_kg = if weeks <= 4.0 {
        weight
    } else {
        let rate = if athlete.age.is_some_and(|a| a >= 65) {
            0.0225
        } else {
            0.015
        };
        let inc = increment_kg(&planned.exercise_id);
        let kg = weight * (1.0 - (rate * (weeks - 3.0)).min(0.35));
        // Rounded down to err light, but never past the 35% cap.
        let floor = (kg / inc).floor() * inc;
        floor.max((weight * 0.65 / inc).ceil() * inc).min(weight)
    };
    Some(Target {
        weight_kg,
        reps: first_reps.clamp(planned.rep_min, planned.rep_max),
        step: Step::Comeback {
            weeks: weeks.round() as u8,
            lighter_pct: ((1.0 - weight_kg / weight) * 100.0).round() as u8,
        },
    })
}

/// The heaviest weight in `sets` and the sets done at it, in order.
fn top_sets(sets: &[SetLog]) -> (f32, Vec<&SetLog>) {
    let weight = sets.iter().map(|s| s.weight_kg).fold(0.0, f32::max);
    (
        weight,
        sets.iter().filter(|s| s.weight_kg == weight).collect(),
    )
}

/// What to aim for next time on `planned`, given the workout history. The
/// first time, a guess from other lifts or from the athlete's build.
pub fn next_target(
    planned: &PlannedExercise,
    history: &[WorkoutLog],
    athlete: &Athlete,
    now_ms: i64,
) -> Target {
    let recent = recent_sets(history, &planned.exercise_id);
    let Some(last) = recent.first() else {
        return first_guess(planned, history, athlete).unwrap_or(Target {
            weight_kg: 0.0,
            reps: planned.rep_min,
            step: Step::Start,
        });
    };
    // The heaviest weight is the working weight: a lighter set before it
    // was a feeler, and one after it a back-off. The first set at that
    // weight shows the freshest effort.
    let (weight, last) = top_sets(last);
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
    // The first set decides: later sets are tired sets, and most lifters
    // log fewer reps in reserve than they had (Halperin et al. 2022).
    let spare = last[0].rir.is_none_or(|r| r >= planned.rir_min);
    let easy = last
        .iter()
        .all(|s| s.rir.is_some_and(|r| r >= planned.rir_max));
    let short = |sets: &[&SetLog]| sets[0].reps < planned.rep_min;
    let inc = increment_kg(&planned.exercise_id);
    let best = recent_best(history, planned);

    let (weight_kg, reps, step) = if topped && easy && 2.0 * inc <= weight * 0.1 {
        (weight + 2.0 * inc, planned.rep_min, Step::Jump)
    } else if topped && spare {
        (weight + inc, planned.rep_min, Step::AddWeight)
    } else if topped {
        (weight, planned.rep_max, Step::Hold)
    } else if short(&last) {
        let twice = recent.get(1).is_some_and(|before| {
            let (before_kg, before) = top_sets(before);
            short(&before) && before_kg == weight
        });
        if twice {
            // About 10% lighter, to the nearest weight the equipment can make.
            let lighter = ((weight * 0.9) / inc).round() * inc;
            (lighter.max(inc), planned.rep_min, Step::Reduce)
        } else {
            (weight, planned.rep_min, Step::Repeat)
        }
    } else if weight < best
        && spare
        && first_reps >= planned.rep_min
        && last.iter().all(|s| s.reps >= first_reps)
    {
        // Back toward a weight lifted recently: about 5% a session, never
        // past it, rather than a rep at a time.
        let up = ((weight * 1.05) / inc).round() * inc;
        (
            up.max(weight + inc).min(best),
            first_reps.min(planned.rep_max),
            Step::Climb,
        )
    } else {
        (weight, (first_reps + 1).min(planned.rep_max), Step::AddReps)
    };
    let usual = Target {
        weight_kg,
        reps,
        step,
    };
    // After a break, never heavier than the comeback weight.
    match comeback(planned, history, athlete, now_ms, weight, first_reps) {
        Some(back) if back.weight_kg <= usual.weight_kg => back,
        _ => usual,
    }
}

/// The rest of the sets after the first, when the first shows that a comeback
/// or climb guessed the weight wrong; `None` to keep the target.
pub fn after_first_set(
    planned: &PlannedExercise,
    target: &Target,
    first: &SetLog,
) -> Option<Target> {
    let guessed = matches!(target.step, Step::Comeback { .. } | Step::Climb);
    if !guessed || first.weight_kg <= 0.0 {
        return None;
    }
    // A set short of the target ended at failure; one on target needs its
    // reps in reserve to say anything.
    let rir = if first.reps < target.reps {
        0
    } else {
        first.rir?
    };
    let max = e1rm(&SetLog {
        rir: Some(rir),
        ..first.clone()
    });
    // Epley the other way round, for the target reps with the middle of the
    // planned reps in reserve: about 10% either way at most, rounded down.
    let aim = f32::from(target.reps) + f32::from(planned.rir_min + planned.rir_max) / 2.0;
    let w = first.weight_kg;
    let inc = increment_kg(&planned.exercise_id);
    let weight_kg = ((max / (1.0 + aim / 30.0)).clamp(w * 0.9, w * 1.1) / inc).floor() * inc;
    let step = if weight_kg < w {
        Step::Lighter
    } else if weight_kg > w {
        Step::Heavier
    } else {
        return None;
    };
    Some(Target {
        weight_kg: weight_kg.max(inc),
        reps: target.reps,
        step,
    })
}

const CLIMB_WHY: &str = "Back up toward a weight you lifted recently, faster than a rep at a time.";

fn jump_why(planned: &PlannedExercise) -> String {
    format!(
        "Up {} kg: every set reached {} with {} or more reps left last time.",
        fmt_kg(2.0 * increment_kg(&planned.exercise_id)),
        planned.rep_max,
        planned.rir_max
    )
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
            Step::Estimate(basis) => format!(
                "First time: try {goal}, a guess from your {}. Adjust after set 1 so each set ends with {}–{} reps left.",
                basis.source(),
                planned.rir_min,
                planned.rir_max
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
            Step::Climb => format!("Target: {goal}. {CLIMB_WHY}"),
            Step::Jump => format!("Target: {goal}. {}", jump_why(planned)),
            Step::Comeback { .. } | Step::Lighter | Step::Heavier => {
                format!("Target: {goal}. {}", self.reason(planned))
            }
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
            Step::Estimate(basis) => {
                format!(
                    "First try, from your {}. Adjust after set 1.",
                    basis.source()
                )
            }
            Step::AddReps => "One more rep than last time.".to_string(),
            Step::Hold => "Same weight: last time was harder than planned.".to_string(),
            Step::Repeat => format!("Same weight: last time fell short of {}.", planned.rep_min),
            Step::Reduce => format!(
                "About 10% lighter after falling short of {} twice in a row.",
                planned.rep_min
            ),
            Step::Climb => CLIMB_WHY.to_string(),
            Step::Jump => jump_why(planned),
            Step::Comeback {
                weeks,
                lighter_pct: 0,
            } => format!("First time in {weeks} weeks: the same as last time, no step up."),
            Step::Comeback { weeks, lighter_pct } => format!(
                "First time in {weeks} weeks: {lighter_pct}% lighter, as strength starts to fade after about 3 weeks off."
            ),
            Step::Lighter => {
                "Your first set was harder than planned, so the rest are lighter.".to_string()
            }
            Step::Heavier => {
                "Your first set was easier than planned, so the rest are heavier.".to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::{ExerciseLog, SetKind};
    use crate::standards::Sex;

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

    /// A day after the latest workout: no break.
    fn soon(history: &[WorkoutLog]) -> i64 {
        history.iter().map(|w| w.started_ms).max().unwrap_or(0) + 24 * 60 * 60 * 1000
    }

    fn target(history: &[WorkoutLog]) -> Target {
        next_target(
            &planned("bench-press"),
            history,
            &Athlete::default(),
            soon(history),
        )
    }

    fn man(bodyweight_kg: f32, age: Option<u8>) -> Athlete {
        Athlete {
            bodyweight_kg: Some(bodyweight_kg),
            sex: Some(Sex::Male),
            age,
        }
    }

    /// The lift a first guess came from.
    fn guessed_from(id: &str, history: &[WorkoutLog]) -> &'static str {
        match next_target(&planned(id), history, &Athlete::default(), soon(history)).step {
            Step::Estimate(Basis::Lift(from)) => from,
            step => panic!("{id}: {step:?}"),
        }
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
            Step::Estimate(Basis::Lift("db-bench-press")),
            Step::Estimate(Basis::Body { age: true }),
            Step::AddWeight,
            Step::AddReps,
            Step::Hold,
            Step::Repeat,
            Step::Reduce,
            Step::Climb,
            Step::Jump,
            Step::Comeback {
                weeks: 9,
                lighter_pct: 9,
            },
            Step::Lighter,
            Step::Heavier,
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
        assert_eq!(
            next_target(&p, &h, &Athlete::default(), soon(&h)).weight_kg,
            26.0
        );
    }

    #[test]
    fn top_of_the_range_too_close_to_failure_holds() {
        let h = [session(
            "bench-press",
            &[(60.0, 10, Some(0)), (60.0, 10, Some(1))],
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
    fn only_the_first_set_too_close_to_failure_holds() {
        // Later sets are tired sets: a 0 there is expected, not a warning.
        let h = [session(
            "bench-press",
            &[
                (60.0, 10, Some(1)),
                (60.0, 10, Some(0)),
                (60.0, 10, Some(0)),
            ],
        )];
        assert_eq!(target(&h).step, Step::AddWeight);
    }

    #[test]
    fn top_of_the_range_with_the_most_reps_to_spare_adds_two_steps() {
        let h = [session("bench-press", &[(60.0, 10, Some(3)); 3])];
        let t = target(&h);
        assert_eq!(
            t,
            Target {
                weight_kg: 65.0,
                reps: 6,
                step: Step::Jump
            }
        );
        assert_eq!(
            t.describe(&planned("bench-press")),
            "Target: 65 kg × 6. Up 5 kg: every set reached 10 with 3 or more reps left last time."
        );
        assert_eq!(
            t.reason(&planned("bench-press")),
            "Up 5 kg: every set reached 10 with 3 or more reps left last time."
        );
        // A blank RIR is not a logged 3: one step.
        let h = [session(
            "bench-press",
            &[(60.0, 10, Some(3)), (60.0, 10, Some(3)), (60.0, 10, None)],
        )];
        assert_eq!(target(&h).step, Step::AddWeight);
    }

    #[test]
    fn two_steps_only_when_that_is_at_most_10_percent() {
        let p = planned("db-bench-press");
        let light = [session("db-bench-press", &[(24.0, 10, Some(3)); 3])];
        let t = next_target(&p, &light, &Athlete::default(), soon(&light));
        assert_eq!((t.weight_kg, t.step), (26.0, Step::AddWeight));
        let heavy = [session("db-bench-press", &[(40.0, 10, Some(3)); 3])];
        let t = next_target(&p, &heavy, &Athlete::default(), soon(&heavy));
        assert_eq!((t.weight_kg, t.step), (44.0, Step::Jump));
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
        let t = next_target(&planned("push-up"), &h, &Athlete::default(), soon(&h));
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

    #[test]
    fn first_time_with_bodyweight_and_sex_guesses_from_the_standard() {
        // A man of 80 kg: the Beginner bench is 55 kg. 6-10 reps with 1-3 in
        // reserve is at most 13 from failure: 55 / (1 + 13/30) = 38.4 kg,
        // down to a weight the bar can make.
        let t = next_target(
            &planned("bench-press"),
            &[],
            &man(80.0, Some(30)),
            soon(&[]),
        );
        assert_eq!(
            t,
            Target {
                weight_kg: 37.5,
                reps: 10,
                step: Step::Estimate(Basis::Body { age: true })
            }
        );
        // At 60 the standard is about a quarter lower.
        let older = next_target(
            &planned("bench-press"),
            &[],
            &man(80.0, Some(60)),
            soon(&[]),
        );
        assert_eq!(older.weight_kg, 27.5);
        // Without an age, the standard for 25 to 40.
        let ageless = next_target(&planned("bench-press"), &[], &man(80.0, None), soon(&[]));
        assert_eq!(
            (ageless.weight_kg, ageless.step),
            (37.5, Step::Estimate(Basis::Body { age: false }))
        );
    }

    #[test]
    fn first_time_without_bodyweight_or_sex_stays_open() {
        let unknown = [
            Athlete::default(),
            Athlete {
                sex: None,
                ..man(80.0, Some(30))
            },
            Athlete {
                bodyweight_kg: None,
                ..man(80.0, Some(30))
            },
        ];
        for a in unknown {
            let t = next_target(&planned("bench-press"), &[], &a, soon(&[]));
            assert_eq!((t.weight_kg, t.step), (0.0, Step::Start), "{a:?}");
        }
    }

    #[test]
    fn a_logged_lift_steers_the_guess_for_a_new_one() {
        // Bench 80 x 8 with 2 in reserve is about 107 kg for one. A dumbbell
        // bench beginner handles about a third of a barbell bench per hand:
        // about 37 kg for one, 24 kg per dumbbell for up to 13 from failure.
        let h = [session("bench-press", &[(80.0, 8, Some(2))])];
        let t = next_target(
            &planned("db-bench-press"),
            &h,
            &Athlete::default(),
            soon(&h),
        );
        assert_eq!(
            t,
            Target {
                weight_kg: 24.0,
                reps: 10,
                step: Step::Estimate(Basis::Lift("bench-press"))
            }
        );
        // Bodyweight and sex barely move it: the ratio between lifts matters.
        let known = next_target(
            &planned("db-bench-press"),
            &h,
            &man(80.0, Some(30)),
            soon(&h),
        );
        assert_eq!(known.weight_kg, 24.0);
    }

    #[test]
    fn the_closest_logged_lift_steers_the_guess() {
        let h = [
            session("lat-pulldown", &[(60.0, 10, Some(2))]),
            session("bench-press", &[(80.0, 8, Some(2))]),
            session("leg-extension", &[(50.0, 12, Some(1))]),
        ];
        // Same movement first, then same main muscle.
        assert_eq!(guessed_from("machine-chest-press", &h), "bench-press");
        assert_eq!(guessed_from("cable-fly", &h), "bench-press");
        assert_eq!(guessed_from("seated-cable-row", &h), "lat-pulldown");
        assert_eq!(guessed_from("back-squat", &h), "leg-extension");
        // Nothing alike: the standard for the athlete's build, if known.
        let t = next_target(&planned("db-curl"), &h, &Athlete::default(), soon(&h));
        assert_eq!(t.step, Step::Start);
        let t = next_target(&planned("db-curl"), &h, &man(80.0, None), soon(&h));
        assert_eq!(t.step, Step::Estimate(Basis::Body { age: false }));
    }

    #[test]
    fn two_alike_lifts_give_the_more_careful_guess() {
        // Strong on dumbbells, weaker on the bar: the bar sets the guess.
        let h = [
            session("bench-press", &[(80.0, 8, Some(2))]),
            session("db-bench-press", &[(34.0, 10, Some(2))]),
        ];
        assert_eq!(guessed_from("machine-chest-press", &h), "bench-press");
    }

    #[test]
    fn a_guess_is_never_lighter_than_the_equipment_allows() {
        let small = Athlete {
            bodyweight_kg: Some(50.0),
            sex: Some(Sex::Female),
            age: Some(30),
        };
        // The empty bar is the lightest barbell lift.
        assert_eq!(
            next_target(&planned("barbell-curl"), &[], &small, soon(&[])).weight_kg,
            20.0
        );
        // The lightest dumbbell step.
        assert_eq!(
            next_target(&planned("db-rear-delt-fly"), &[], &small, soon(&[])).weight_kg,
            2.0
        );
    }

    #[test]
    fn no_guess_for_bodyweight_work_or_a_lift_without_a_standard() {
        let h = [session("bench-press", &[(80.0, 8, Some(2))])];
        for id in ["push-up", "db-hip-thrust"] {
            let t = next_target(&planned(id), &h, &man(80.0, Some(30)), soon(&h));
            assert_eq!((t.weight_kg, t.step), (0.0, Step::Start), "{id}");
        }
        // Bodyweight sets say nothing about how much to load.
        let h = [session("push-up", &[(0.0, 15, Some(2))])];
        let t = next_target(
            &planned("db-bench-press"),
            &h,
            &Athlete::default(),
            soon(&h),
        );
        assert_eq!(t.step, Step::Start);
    }

    #[test]
    fn a_first_guess_says_where_it_came_from_and_to_adjust() {
        let p = planned("db-bench-press");
        let t = Target {
            weight_kg: 24.0,
            reps: 10,
            step: Step::Estimate(Basis::Lift("bench-press")),
        };
        assert_eq!(
            t.describe(&p),
            "First time: try 24 kg × 10, a guess from your Bench Press. Adjust after set 1 so each set ends with 1–3 reps left."
        );
        assert_eq!(
            t.reason(&p),
            "First try, from your Bench Press. Adjust after set 1."
        );
        let body = |age| Target {
            step: Step::Estimate(Basis::Body { age }),
            ..t.clone()
        };
        assert!(
            body(true)
                .reason(&p)
                .starts_with("First try, from your bodyweight, sex and age. ")
        );
        assert!(
            body(false)
                .reason(&p)
                .starts_with("First try, from your bodyweight and sex. ")
        );
        assert!(Step::Start.first_time() && body(true).step.first_time());
        assert!(!Step::AddReps.first_time());
    }

    #[test]
    fn a_heavier_set_after_a_light_first_one_sets_the_next_target() {
        // The first set was a guess that felt light, so the rest went heavier.
        let h = [session(
            "bench-press",
            &[(40.0, 12, Some(5)), (50.0, 8, Some(2)), (50.0, 8, Some(2))],
        )];
        assert_eq!(
            target(&h),
            Target {
                weight_kg: 50.0,
                reps: 9,
                step: Step::AddReps
            }
        );
        // Short twice at the same top weight, after lighter first sets.
        let short = session("bench-press", &[(60.0, 8, Some(3)), (80.0, 4, Some(0))]);
        assert_eq!(target(&[short.clone(), short]).step, Step::Reduce);
    }

    /// A session `weeks` weeks after the start.
    fn at(weeks: i64, mut w: WorkoutLog) -> WorkoutLog {
        w.started_ms = weeks * 7 * 24 * 60 * 60 * 1000;
        w
    }

    #[test]
    fn below_a_recent_best_the_weight_climbs_about_5_percent_a_session() {
        let best = at(0, session("bench-press", &[(80.0, 8, Some(2)); 3]));
        let lighter = at(1, session("bench-press", &[(72.5, 7, Some(2)); 3]));
        let t = target(&[best.clone(), lighter]);
        assert_eq!(
            t,
            Target {
                weight_kg: 75.0,
                reps: 7,
                step: Step::Climb
            }
        );
        assert_eq!(
            t.describe(&planned("bench-press")),
            "Target: 75 kg × 7. Back up toward a weight you lifted recently, faster than a rep at a time."
        );
        // Never past the best: 75 kg × 1.05 rounds to 80, the best itself.
        let closer = at(2, session("bench-press", &[(75.0, 7, Some(2)); 3]));
        let t = target(&[best.clone(), closer]);
        assert_eq!((t.weight_kg, t.reps, t.step), (80.0, 7, Step::Climb));
        // Back at the best, one more rep again.
        let there = at(3, session("bench-press", &[(80.0, 7, Some(2)); 3]));
        assert_eq!(target(&[best, there]).step, Step::AddReps);
    }

    #[test]
    fn a_weight_never_lifted_for_the_bottom_of_the_range_is_no_best() {
        // 80 kg only ever got 5 reps, so the best to climb back to is 77.5 kg.
        let h = [
            at(0, session("bench-press", &[(77.5, 8, Some(2)); 3])),
            at(1, session("bench-press", &[(80.0, 5, Some(0)); 3])),
            at(2, session("bench-press", &[(75.0, 6, Some(2)); 3])),
        ];
        let t = target(&h);
        assert_eq!((t.weight_kg, t.step), (77.5, Step::Climb));
    }

    #[test]
    fn a_best_older_than_16_weeks_is_not_climbed_to() {
        let h = [
            at(0, session("bench-press", &[(80.0, 8, Some(2)); 3])),
            at(17, session("bench-press", &[(72.5, 7, Some(2)); 3])),
        ];
        assert_eq!(target(&h).step, Step::AddReps);
    }

    #[test]
    fn no_climb_after_a_set_short_of_the_range_or_too_close_to_failure() {
        let best = at(0, session("bench-press", &[(80.0, 8, Some(2)); 3]));
        let short = at(
            1,
            session("bench-press", &[(72.5, 8, Some(2)), (72.5, 5, Some(1))]),
        );
        assert_eq!(target(&[best.clone(), short]).step, Step::AddReps);
        let hard = at(1, session("bench-press", &[(72.5, 8, Some(0)); 3]));
        assert_eq!(target(&[best, hard]).step, Step::AddReps);
    }

    /// The bench target `days` days after the last workout in `history`.
    fn back_after(days: i64, history: &[WorkoutLog], athlete: &Athlete) -> Target {
        let last = history.iter().map(|w| w.started_ms).max().unwrap_or(0);
        let now = last + days * 24 * 60 * 60 * 1000;
        next_target(&planned("bench-press"), history, athlete, now)
    }

    #[test]
    fn a_break_under_2_weeks_changes_nothing() {
        let h = [session("bench-press", &[(80.0, 8, Some(2)); 3])];
        assert_eq!(back_after(13, &h, &Athlete::default()), target(&h));
    }

    #[test]
    fn after_2_to_4_weeks_off_the_last_session_is_repeated() {
        let h = [session("bench-press", &[(80.0, 10, Some(2)); 3])];
        let t = back_after(20, &h, &Athlete::default());
        assert_eq!(
            t,
            Target {
                weight_kg: 80.0,
                reps: 10,
                step: Step::Comeback {
                    weeks: 3,
                    lighter_pct: 0
                }
            }
        );
        assert_eq!(
            t.reason(&planned("bench-press")),
            "First time in 3 weeks: the same as last time, no step up."
        );
        assert_eq!(back_after(28, &h, &Athlete::default()).weight_kg, 80.0);
    }

    #[test]
    fn after_more_than_4_weeks_off_the_weight_is_cut() {
        // Other lifts in the meantime don't count: the gap is this exercise's.
        let mut squat = session("squat", &[(100.0, 8, Some(2)); 3]);
        squat.started_ms = 8 * 7 * 24 * 60 * 60 * 1000;
        let h = [session("bench-press", &[(80.0, 8, Some(2)); 3]), squat];
        // 9 weeks off: (9 - 3) × 1.5% = 9%, so 72.8 kg, down to 72.5.
        let t = back_after(9 * 7 - 8 * 7, &h, &Athlete::default());
        assert_eq!(
            t,
            Target {
                weight_kg: 72.5,
                reps: 8,
                step: Step::Comeback {
                    weeks: 9,
                    lighter_pct: 9
                }
            }
        );
        assert_eq!(
            t.describe(&planned("bench-press")),
            "Target: 72.5 kg × 8. First time in 9 weeks: 9% lighter, as strength starts to fade after about 3 weeks off."
        );
    }

    #[test]
    fn from_65_the_cut_is_bigger() {
        let h = [session("bench-press", &[(80.0, 8, Some(2)); 3])];
        // 6 weeks past the first 3 at 2.25%: 13.5%, so 69.2 kg, down to 67.5.
        let t = back_after(63, &h, &man(80.0, Some(68)));
        assert_eq!(t.weight_kg, 67.5);
        assert_eq!(back_after(63, &h, &man(80.0, Some(64))).weight_kg, 72.5);
    }

    #[test]
    fn the_cut_is_at_most_35_percent() {
        let h = [session("bench-press", &[(80.0, 8, Some(2)); 3])];
        // 80 × 0.65 = 52 kg: down to 50 would pass the cap, so 52.5.
        assert_eq!(back_after(365, &h, &Athlete::default()).weight_kg, 52.5);
    }

    #[test]
    fn a_light_lift_is_never_cut_past_35_percent() {
        // 10 weeks off: 10.5% of 5 kg leaves 4.5 kg, and 2.5 kg would be 50%
        // lighter, so 5 kg again.
        let h = [session("bench-press", &[(5.0, 8, Some(2)); 3])];
        let t = back_after(70, &h, &Athlete::default());
        assert_eq!(t.weight_kg, 5.0);
        assert_eq!(
            t.reason(&planned("bench-press")),
            "First time in 10 weeks: the same as last time, no step up."
        );
        // 25 kg leaves 22.4 kg: down to 20, a step more, to err light.
        let h = [session("bench-press", &[(25.0, 8, Some(2)); 3])];
        assert_eq!(back_after(70, &h, &Athlete::default()).weight_kg, 20.0);
    }

    #[test]
    fn a_deload_counts_as_doing_the_exercise() {
        let mut deload = session("bench-press", &[(60.0, 8, Some(4)); 3]);
        deload.deload = true;
        deload.started_ms = 3 * 7 * 24 * 60 * 60 * 1000;
        let h = [session("bench-press", &[(80.0, 8, Some(2)); 3]), deload];
        let t = back_after(10, &h, &Athlete::default());
        assert_eq!((t.weight_kg, t.reps, t.step), (80.0, 9, Step::AddReps));
    }

    #[test]
    fn a_lighter_usual_target_stays() {
        // Short of the range twice: 10% lighter beats repeating 80 kg.
        let h = [
            at(0, session("bench-press", &[(80.0, 5, Some(0)); 3])),
            at(1, session("bench-press", &[(80.0, 5, Some(0)); 3])),
        ];
        let t = back_after(20, &h, &Athlete::default());
        assert_eq!((t.weight_kg, t.step), (72.5, Step::Reduce));
    }

    fn first_set(weight_kg: f32, reps: u8, rir: Option<u8>) -> SetLog {
        SetLog {
            weight_kg,
            reps,
            rir,
            done: true,
            ..SetLog::default()
        }
    }

    fn back() -> Target {
        Target {
            weight_kg: 72.5,
            reps: 8,
            step: Step::Comeback {
                weeks: 9,
                lighter_pct: 9,
            },
        }
    }

    #[test]
    fn a_first_set_short_of_the_target_lightens_the_rest_by_about_10_percent_at_most() {
        let p = planned("bench-press");
        // 5 reps to failure at 72.5 kg is 84.6 kg once (Epley); 8 reps with 2
        // left is 63.4 kg, past the 10% limit of 65.3, so 65 on the plates.
        let t = after_first_set(&p, &back(), &first_set(72.5, 5, None));
        assert_eq!(
            t,
            Some(Target {
                weight_kg: 65.0,
                reps: 8,
                step: Step::Lighter
            })
        );
        assert_eq!(
            t.unwrap().reason(&p),
            "Your first set was harder than planned, so the rest are lighter."
        );
    }

    #[test]
    fn a_first_set_with_reps_to_spare_makes_the_rest_heavier() {
        let p = planned("bench-press");
        // 8 reps with 6 left is 106.3 kg once; 8 with 2 left is 79.8, so 77.5.
        let t = after_first_set(&p, &back(), &first_set(72.5, 8, Some(6)));
        assert_eq!(
            t,
            Some(Target {
                weight_kg: 77.5,
                reps: 8,
                step: Step::Heavier
            })
        );
        assert_eq!(
            t.unwrap().reason(&p),
            "Your first set was easier than planned, so the rest are heavier."
        );
        // As planned, or no reps in reserve logged: keep the target.
        assert_eq!(
            after_first_set(&p, &back(), &first_set(72.5, 8, Some(2))),
            None
        );
        assert_eq!(
            after_first_set(&p, &back(), &first_set(72.5, 8, None)),
            None
        );
    }

    #[test]
    fn after_a_climb_too_but_not_after_a_usual_step() {
        let p = planned("bench-press");
        let mut t = Target {
            weight_kg: 80.0,
            reps: 8,
            step: Step::Climb,
        };
        assert_eq!(
            after_first_set(&p, &t, &first_set(80.0, 4, None)).map(|t| t.step),
            Some(Step::Lighter)
        );
        t.step = Step::AddReps;
        assert_eq!(after_first_set(&p, &t, &first_set(80.0, 4, None)), None);
    }
}
