//! Auto progression: the weight and reps to aim for next time on each
//! exercise, from what was lifted before.
//!
//! Double progression steered by reps in reserve: add reps inside the planned
//! range, add load once every set reaches the top of the range with reps to
//! spare (two steps when every set had the most planned), and back off when
//! the bottom of the range is missed twice in a row. After 2 weeks or more
//! away from an exercise, the last weight again, lighter past 4 weeks.
//! The first time on an exercise, a guess from a similar lift or from the
//! strength standards for the athlete's build.

use std::cmp::Reverse;

use crate::catalog::{Exercise, Load, exercise};
use crate::log::{SetLog, WorkoutLog, e1rm, fmt_kg};
use crate::program::PlannedExercise;
use crate::standards::{Athlete, Sex, beginner_max};
use crate::units::Units;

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
    /// than planned. Once only: the next time, the weight goes up.
    Hold,
    /// Missed the bottom of the range once: same weight again.
    Repeat,
    /// Missed the bottom of the range twice in a row at the same weight.
    Reduce,
    /// Below a weight lifted in the last 16 weeks, breaks of over 4 weeks not
    /// counted: about 5% heavier, up to it.
    Climb,
    /// Every set reached the top of the range with the most reps in reserve
    /// planned: two load steps, when that is at most 10% heavier.
    Jump,
    /// First time on the exercise in 2 weeks or more: the last weight again,
    /// or lighter after more than 4 weeks.
    Comeback { weeks: u8, lighter_pct: u8 },
    /// The rest of today's sets, after an open set 1 showed the weight is off.
    AfterFirstSet { heavier: bool },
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

    /// Set 1 is an open set: as many reps as possible, stopping with about 2
    /// left, so the rest of the session can be corrected. Only where the
    /// weight is a guess: back after a break, or climbing back.
    pub fn open_first_set(self) -> bool {
        matches!(self, Step::Comeback { .. } | Step::Climb)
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

/// Smallest sensible jump for the exercise, in the athlete's unit.
pub fn increment(exercise_id: &str, units: Units) -> f32 {
    units.step(exercise(exercise_id).map_or(Load::Stack, Exercise::load))
}

/// The lightest load the equipment makes: the empty bar, or one step.
fn lightest(ex: &Exercise, units: Units) -> f32 {
    if ex.load() == Load::Barbell {
        units.bar()
    } else {
        units.step(ex.load())
    }
}

/// The lightest a cut from `weight` may go: the empty bar, or one step. A
/// bar that was lighter than the usual one can still come down.
pub(crate) fn lightest_from(exercise_id: &str, weight: f32, units: Units) -> f32 {
    match exercise(exercise_id).map(|ex| lightest(ex, units)) {
        Some(lightest) if weight >= lightest => lightest,
        _ => increment(exercise_id, units),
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
    let units = athlete.units;
    let step = units.step(ex.load());
    // Epley the other way round: the weight that allows this many reps.
    let reps_to_failure = planned.rep_max.saturating_add(planned.rir_max);
    let weight = units.from_kg(max / (1.0 + f32::from(reps_to_failure) / 30.0));
    Some(Target {
        weight_kg: units.to_kg(((weight / step).floor() * step).max(lightest(ex, units))),
        reps: planned.rep_max,
        step: Step::Estimate(basis),
    })
}

/// A working set as the rules see it: the weight in the athlete's unit, as
/// their gym can load it (`Units::loadable`).
struct Done {
    weight: f32,
    /// As lifted, in kilograms.
    kg: f32,
    reps: u8,
    rir: Option<u8>,
}

/// The working sets of `sets`.
fn working(sets: &[SetLog], step: f32, units: Units) -> Vec<Done> {
    sets.iter()
        .filter(|s| s.working())
        .map(|s| Done {
            weight: units.loadable(s.weight_kg, step),
            kg: s.weight_kg,
            reps: s.reps,
            rir: s.rir,
        })
        .collect()
}

/// Completed working sets for this exercise in the most recent workouts,
/// newest first. Warm-ups, drop sets and deload weeks are left out: they are
/// meant to be lighter, so they say nothing about the working weight.
fn recent_sets(history: &[WorkoutLog], exercise_id: &str, units: Units) -> Vec<Vec<Done>> {
    let step = increment(exercise_id, units);
    history
        .iter()
        .rev()
        .filter(|w| !w.deload)
        .filter_map(|w| {
            w.exercises
                .iter()
                .find(|e| e.planned.exercise_id == exercise_id)
        })
        .map(|e| working(&e.sets, step, units))
        .filter(|sets| !sets.is_empty())
        .take(2)
        .collect()
}

/// How far back a weight counts as one to climb back to.
const CLIMB_WEEKS: i64 = 16;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Time away past which strength is likely lost: the weight comes down, and
/// the time doesn't count toward `CLIMB_WEEKS`.
const BREAK_MS: i64 = 28 * DAY_MS;

/// When `exercise_id` was last trained, deload weeks included.
fn last_trained_ms(history: &[WorkoutLog], exercise_id: &str) -> Option<i64> {
    history
        .iter()
        .filter(|w| {
            w.exercises
                .iter()
                .any(|e| e.planned.exercise_id == exercise_id && e.sets.iter().any(SetLog::working))
        })
        .map(|w| w.started_ms)
        .max()
}

/// The heaviest weight lifted for at least `rep_min` reps on every set at it,
/// in the 16 weeks up to the latest session of the exercise, breaks of over
/// 4 weeks not counted. Deloads are left out, as in `recent_sets`.
fn recent_best(history: &[WorkoutLog], planned: &PlannedExercise, units: Units) -> f32 {
    let step = increment(&planned.exercise_id, units);
    let mut sessions: Vec<(i64, Vec<Done>)> = history
        .iter()
        .filter(|w| !w.deload)
        .filter_map(|w| {
            let e = w
                .exercises
                .iter()
                .find(|e| e.planned.exercise_id == planned.exercise_id)?;
            let sets = working(&e.sets, step, units);
            (!sets.is_empty()).then_some((w.started_ms, sets))
        })
        .collect();
    sessions.sort_by_key(|(ms, _)| Reverse(*ms));
    // Weeks of training between each session and the latest.
    let mut later = None;
    let mut trained_ms = 0;
    sessions
        .iter()
        .take_while(|(ms, _)| {
            let gap = later.replace(*ms).map_or(0, |l: i64| l - ms);
            trained_ms += if gap > BREAK_MS { 0 } else { gap };
            trained_ms <= CLIMB_WEEKS * 7 * DAY_MS
        })
        .filter_map(|(_, sets)| {
            let (weight, top) = top_sets(sets);
            top.iter()
                .all(|s| s.reps >= planned.rep_min)
                .then_some(weight)
        })
        .fold(0.0, f32::max)
}

/// The heaviest weight in `sets` and the sets done at it, in order.
fn top_sets(sets: &[Done]) -> (f32, Vec<&Done>) {
    let weight = sets.iter().map(|s| s.weight).fold(0.0, f32::max);
    (weight, sets.iter().filter(|s| s.weight == weight).collect())
}

/// What to aim for next time on `planned`, given the workout history. The
/// first time, a guess from other lifts or from the athlete's build. The
/// weights are worked out in the athlete's unit, so each one can be loaded.
pub fn next_target(
    planned: &PlannedExercise,
    history: &[WorkoutLog],
    athlete: &Athlete,
    now_ms: i64,
) -> Target {
    let units = athlete.units;
    let recent = recent_sets(history, &planned.exercise_id, units);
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

    let inc = increment(&planned.exercise_id, units);
    let lightest = lightest_from(&planned.exercise_id, weight, units);
    let off_ms = last_trained_ms(history, &planned.exercise_id).map_or(0, |ms| now_ms - ms);
    let comeback = (off_ms >= 14 * DAY_MS).then(|| {
        // Back after a break: the last weight again, and after 4 weeks lighter
        // by the strength likely lost, about 1.5% a week past the third
        // (2.25% from 65), at most 35%.
        let cut = if off_ms > BREAK_MS {
            let rate = if athlete.age.is_some_and(|a| a >= 65) {
                0.0225
            } else {
                0.015
            };
            (rate * (off_ms as f32 / (7 * DAY_MS) as f32 - 3.0)).min(0.35)
        } else {
            0.0
        };
        let lighter = if cut > 0.0 {
            // Down to a plate to err light, but never past the 35% cap.
            let floor = ((weight * (1.0 - cut)) / inc).floor() * inc;
            floor
                .max((weight * 0.65 / inc).ceil() * inc)
                .max(lightest)
                .min(weight)
        } else {
            weight
        };
        Target {
            weight_kg: units.to_kg(lighter),
            reps: first_reps.clamp(planned.rep_min, planned.rep_max),
            step: Step::Comeback {
                weeks: (off_ms / (7 * DAY_MS)).min(255) as u8,
                lighter_pct: ((1.0 - lighter / weight) * 100.0).round() as u8,
            },
        }
    });

    let topped = last.iter().all(|s| s.reps >= planned.rep_max);
    // The first set decides: later sets are tired sets, and most lifters
    // log fewer reps in reserve than they had (Halperin et al. 2022).
    let spare = last[0].rir.is_none_or(|r| r >= planned.rir_min);
    let easy = last
        .iter()
        .all(|s| s.rir.is_some_and(|r| r >= planned.rir_max));
    // Every set at the top at this weight the time before too: it held then,
    // and once is enough when the logged reps in reserve run low.
    let held = recent.get(1).is_some_and(|before| {
        let (before_weight, before) = top_sets(before);
        before_weight == weight && before.iter().all(|s| s.reps >= planned.rep_max)
    });
    let short = |sets: &[&Done]| sets[0].reps < planned.rep_min;
    let best = recent_best(history, planned, units);

    let (weight, reps, step) = if topped && easy && 2.0 * inc <= weight * 0.1 {
        (weight + 2.0 * inc, planned.rep_min, Step::Jump)
    } else if topped && (spare || held) {
        (weight + inc, planned.rep_min, Step::AddWeight)
    } else if topped {
        (weight, planned.rep_max, Step::Hold)
    } else if short(&last) {
        let twice = recent.get(1).is_some_and(|before| {
            let (before_weight, before) = top_sets(before);
            short(&before) && before_weight == weight
        });
        // About 10% lighter, to the nearest weight the equipment can make.
        let lighter = (((weight * 0.9) / inc).round() * inc).max(lightest);
        if twice && lighter < weight {
            (lighter, planned.rep_min, Step::Reduce)
        } else {
            // Missed in the other unit, before a switch: rounding must not
            // make it heavier, except up to the bar.
            let again = units
                .loadable_down(last[0].kg, inc)
                .max(lightest.min(weight));
            (again, planned.rep_min, Step::Repeat)
        }
    } else if weight < best && spare && last.iter().all(|s| s.reps >= planned.rep_min) {
        // Back toward a weight lifted before: about 5% a session, never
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
        weight_kg: units.to_kg(weight),
        reps,
        step,
    };
    // After a break, never heavier than the comeback weight.
    match comeback {
        Some(back) if back.weight_kg <= usual.weight_kg => back,
        _ => usual,
    }
}

const CLIMB_WHY: &str = "Back up toward a weight you lifted before, faster than a rep at a time.";

/// The rest of today's sets when an open set 1 shows `target` is off: 3 or
/// more reps short, about 5% lighter; 4 or more past it, about 5% heavier.
/// `None` when set 1 wasn't open, was done at another weight, or was close.
pub fn after_first_set(
    planned: &PlannedExercise,
    target: &Target,
    first: &SetLog,
    units: Units,
) -> Option<Target> {
    if !target.step.open_first_set()
        || first.weight_kg != target.weight_kg
        || first.weight_kg <= 0.0
    {
        return None;
    }
    let inc = increment(&planned.exercise_id, units);
    let done = units.loadable(first.weight_kg, inc);
    let heavier = if first.reps.saturating_add(3) <= target.reps {
        false
    } else if first.reps >= target.reps.saturating_add(4) {
        true
    } else {
        return None;
    };
    let weight = if heavier {
        (((done * 1.05) / inc).round() * inc).max(done + inc)
    } else {
        (((done * 0.95) / inc).round() * inc)
            .min(done - inc)
            .max(lightest_from(&planned.exercise_id, done, units))
    };
    if !heavier && weight >= done {
        return None;
    }
    Some(Target {
        weight_kg: units.to_kg(weight),
        reps: target.reps,
        step: Step::AfterFirstSet { heavier },
    })
}

fn first_set_why(heavier: bool) -> &'static str {
    if heavier {
        "Set 1 went 4 or more reps past the target: about 5% heavier for the rest."
    } else {
        "Set 1 fell 3 or more reps short: about 5% lighter for the rest."
    }
}

fn comeback_why(weeks: u8, lighter_pct: u8) -> String {
    if lighter_pct == 0 {
        format!("First time in {weeks} weeks: the same as last time, to see where you are.")
    } else {
        format!("First time in {weeks} weeks: {lighter_pct}% lighter to ease back in.")
    }
}

/// "5 lb" for `steps` steps of the exercise.
fn up(planned: &PlannedExercise, steps: f32, units: Units) -> String {
    let jump = steps * increment(&planned.exercise_id, units);
    format!("{} {}", fmt_kg(jump), units.weight())
}

fn jump_why(planned: &PlannedExercise, units: Units) -> String {
    format!(
        "Up {}: every set reached {} with {} or more reps left last time.",
        up(planned, 2.0, units),
        planned.rep_max,
        planned.rir_max
    )
}

impl Target {
    /// One line for the workout screen, saying what to do and why.
    pub fn describe(&self, planned: &PlannedExercise, units: Units) -> String {
        let goal = format!("{} × {}", units.text(self.weight_kg), self.reps);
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
                "Target: {goal}. Up {}: every set reached {} last time.",
                up(planned, 1.0, units),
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
            Step::Jump => format!("Target: {goal}. {}", jump_why(planned, units)),
            Step::Comeback { weeks, lighter_pct } => {
                format!("Target: {goal}. {}", comeback_why(weeks, lighter_pct))
            }
            Step::AfterFirstSet { heavier } => {
                format!("Target: {goal}. {}", first_set_why(heavier))
            }
        }
    }

    /// Why this target, without repeating the weight and reps the workout
    /// screen already shows.
    pub fn reason(&self, planned: &PlannedExercise, units: Units) -> String {
        match self.step {
            Step::Start => format!(
                "First time: pick a weight you can lift {}–{} times.",
                planned.rep_min, planned.rep_max
            ),
            Step::AddWeight => format!(
                "Up {}: every set reached {} last time.",
                up(planned, 1.0, units),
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
            Step::Jump => jump_why(planned, units),
            Step::Comeback { weeks, lighter_pct } => comeback_why(weeks, lighter_pct),
            Step::AfterFirstSet { heavier } => first_set_why(heavier).to_string(),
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
            ..Athlete::default()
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
            t.describe(&planned("bench-press"), Units::Metric)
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
            t.describe(&planned("bench-press"), Units::Metric),
            "Target: 62.5 kg × 6. Up 2.5 kg: every set reached 10 last time."
        );
        assert_eq!(
            t.reason(&planned("bench-press"), Units::Metric),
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
                weeks: 6,
                lighter_pct: 9,
            },
            Step::Comeback {
                weeks: 3,
                lighter_pct: 0,
            },
            Step::AfterFirstSet { heavier: false },
            Step::AfterFirstSet { heavier: true },
        ] {
            let t = Target {
                weight_kg: 62.5,
                reps: 9,
                step,
            };
            let why = t.reason(&p, Units::Metric);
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
    fn the_weight_holds_only_once() {
        let hard = session("bench-press", &[(60.0, 10, Some(0)); 2]);
        assert_eq!(target(std::slice::from_ref(&hard)).step, Step::Hold);
        // Every set at the top twice in a row: up, however hard it felt.
        let t = target(&[hard.clone(), hard.clone()]);
        assert_eq!((t.weight_kg, t.reps, t.step), (62.5, 6, Step::AddWeight));
        // Not when the time before was lighter, or short of the top.
        for before in [(57.5, 10), (60.0, 9)] {
            let before = session("bench-press", &[(before.0, before.1, Some(0)); 2]);
            assert_eq!(target(&[before, hard.clone()]).step, Step::Hold);
        }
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
            t.describe(&planned("bench-press"), Units::Metric),
            "Target: 65 kg × 6. Up 5 kg: every set reached 10 with 3 or more reps left last time."
        );
        assert_eq!(
            t.reason(&planned("bench-press"), Units::Metric),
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
            t.describe(&planned("push-up"), Units::Metric),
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
            ..Athlete::default()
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
            t.describe(&p, Units::Metric),
            "First time: try 24 kg × 10, a guess from your Bench Press. Adjust after set 1 so each set ends with 1–3 reps left."
        );
        assert_eq!(
            t.reason(&p, Units::Metric),
            "First try, from your Bench Press. Adjust after set 1."
        );
        let body = |age| Target {
            step: Step::Estimate(Basis::Body { age }),
            ..t.clone()
        };
        assert!(
            body(true)
                .reason(&p, Units::Metric)
                .starts_with("First try, from your bodyweight, sex and age. ")
        );
        assert!(
            body(false)
                .reason(&p, Units::Metric)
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
            t.describe(&planned("bench-press"), Units::Metric),
            "Target: 75 kg × 7. Back up toward a weight you lifted before, faster than a rep at a time."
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
        // 4 weeks apart is training, not a break.
        let mut h = vec![at(0, session("bench-press", &[(80.0, 8, Some(2)); 3]))];
        for weeks in [4, 8, 12, 16] {
            h.push(at(weeks, session("bench-press", &[(72.5, 7, Some(2)); 3])));
        }
        assert_eq!(target(&h).step, Step::Climb);
        h.push(at(17, session("bench-press", &[(72.5, 7, Some(2)); 3])));
        assert_eq!(target(&h).step, Step::AddReps);
    }

    #[test]
    fn a_break_of_over_4_weeks_does_not_use_up_the_16_weeks() {
        let best = at(0, session("bench-press", &[(80.0, 8, Some(2)); 3]));
        let mut h = vec![best];
        // 30 weeks off, then lighter for 15 weeks: still climbing back.
        for weeks in 30..=46 {
            h.push(at(weeks, session("bench-press", &[(60.0, 7, Some(2)); 3])));
        }
        assert_eq!(target(&h).step, Step::Climb);
        // Past 16 weeks of training since, it's a new start.
        h.push(at(47, session("bench-press", &[(60.0, 7, Some(2)); 3])));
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

    /// The target `days` days after the start.
    fn on_day(days: i64, history: &[WorkoutLog], athlete: &Athlete) -> Target {
        let now = days * 24 * 60 * 60 * 1000;
        next_target(&planned("bench-press"), history, athlete, now)
    }

    fn before_a_break() -> WorkoutLog {
        at(0, session("bench-press", &[(80.0, 8, Some(2)); 3]))
    }

    #[test]
    fn a_break_under_2_weeks_changes_nothing() {
        let h = [before_a_break()];
        assert_eq!(on_day(13, &h, &Athlete::default()), target(&h));
    }

    #[test]
    fn after_2_to_4_weeks_the_same_weight_and_reps_again() {
        let h = [before_a_break()];
        for (days, weeks) in [(14, 2), (28, 4)] {
            let t = on_day(days, &h, &Athlete::default());
            let step = Step::Comeback {
                weeks,
                lighter_pct: 0,
            };
            assert_eq!(
                t,
                Target {
                    weight_kg: 80.0,
                    reps: 8,
                    step
                }
            );
        }
        let t = on_day(21, &h, &Athlete::default());
        assert_eq!(
            t.reason(&planned("bench-press"), Units::Metric),
            "First time in 3 weeks: the same as last time, to see where you are."
        );
    }

    #[test]
    fn after_a_longer_break_the_weight_comes_down_by_the_weeks_off() {
        // 10 weeks off: 1.5% for each week past 3 is 10.5%, then down to a plate.
        let h = [before_a_break()];
        let t = on_day(70, &h, &Athlete::default());
        let step = Step::Comeback {
            weeks: 10,
            lighter_pct: 13,
        };
        assert_eq!(
            t,
            Target {
                weight_kg: 70.0,
                reps: 8,
                step
            }
        );
        assert_eq!(
            t.describe(&planned("bench-press"), Units::Metric),
            "Target: 70 kg × 8. First time in 10 weeks: 13% lighter to ease back in."
        );
        // From 65, strength fades faster: 2.25% a week is 15.75%.
        assert_eq!(on_day(70, &h, &man(80.0, Some(68))).weight_kg, 65.0);
    }

    #[test]
    fn the_cut_stops_at_35_percent() {
        // 52 kg after a year off: down to 50 would pass the cap, so 52.5.
        let h = [before_a_break()];
        assert_eq!(on_day(52 * 7, &h, &Athlete::default()).weight_kg, 52.5);
    }

    #[test]
    fn a_light_lift_is_never_cut_past_35_percent() {
        // 10 weeks off: 10.5% of 5 kg leaves 4.5 kg, and 2.5 kg would be 50%
        // lighter, so 5 kg again.
        let h = [at(0, session("bench-press", &[(5.0, 8, Some(2)); 3]))];
        let t = on_day(70, &h, &Athlete::default());
        let step = Step::Comeback {
            weeks: 10,
            lighter_pct: 0,
        };
        assert_eq!((t.weight_kg, t.step), (5.0, step));
    }

    #[test]
    fn a_lighter_usual_target_stays() {
        // Short of the range twice: 10% lighter beats repeating 80 kg.
        let h = [
            at(0, session("bench-press", &[(80.0, 5, Some(0)); 3])),
            at(1, session("bench-press", &[(80.0, 5, Some(0)); 3])),
        ];
        let t = on_day(22, &h, &Athlete::default());
        assert_eq!((t.weight_kg, t.step), (72.5, Step::Reduce));
    }

    #[test]
    fn a_deload_counts_as_training_for_the_break() {
        let mut deload = at(9, session("bench-press", &[(72.5, 8, Some(4)); 2]));
        deload.deload = true;
        let h = [before_a_break(), deload];
        assert_eq!(on_day(70, &h, &Athlete::default()).step, Step::AddReps);
    }

    #[test]
    fn after_a_comeback_the_weight_climbs_back() {
        let h = [
            before_a_break(),
            at(10, session("bench-press", &[(70.0, 8, Some(3)); 3])),
        ];
        let t = on_day(73, &h, &Athlete::default());
        assert_eq!((t.weight_kg, t.reps, t.step), (72.5, 8, Step::Climb));
    }

    fn on(step: Step, weight_kg: f32) -> Target {
        Target {
            weight_kg,
            reps: 8,
            step,
        }
    }

    fn set_1(weight_kg: f32, reps: u8) -> SetLog {
        SetLog {
            weight_kg,
            reps,
            done: true,
            ..SetLog::default()
        }
    }

    const BACK: Step = Step::Comeback {
        weeks: 10,
        lighter_pct: 13,
    };

    #[test]
    fn short_twice_with_the_empty_bar_keeps_the_bar() {
        let short = session("bench-press", &[(20.0, 4, Some(0)); 3]);
        let t = target(&[short.clone(), short]);
        // Nothing lighter to load, so it doesn't claim to be lighter.
        assert_eq!((t.weight_kg, t.reps, t.step), (20.0, 6, Step::Repeat));
    }

    #[test]
    fn a_break_never_takes_a_barbell_lift_under_the_bar() {
        let h = [at(0, session("bench-press", &[(22.5, 8, Some(2)); 3]))];
        let t = on_day(140, &h, &Athlete::default());
        assert_eq!(t.weight_kg, 20.0);
        let h = [at(0, session("bench-press", &[(20.0, 8, Some(2)); 3]))];
        let t = on_day(140, &h, &Athlete::default());
        assert_eq!(
            t.reason(&planned("bench-press"), Units::Metric),
            "First time in 20 weeks: the same as last time, to see where you are."
        );
    }

    #[test]
    fn a_short_first_set_with_the_empty_bar_offers_nothing_lighter() {
        let p = planned("bench-press");
        assert_eq!(
            after_first_set(&p, &on(BACK, 20.0), &set_1(20.0, 4), Units::Metric),
            None
        );
    }

    #[test]
    fn a_bar_lighter_than_20_kg_still_comes_down() {
        let short = session("barbell-curl", &[(15.0, 4, Some(0)); 3]);
        let t = next_target(
            &planned("barbell-curl"),
            &[short.clone(), short],
            &Athlete::default(),
            0,
        );
        assert_eq!((t.weight_kg, t.step), (12.5, Step::Reduce));
    }

    #[test]
    fn set_1_is_open_only_after_a_break_or_on_a_climb() {
        assert!(BACK.open_first_set() && Step::Climb.open_first_set());
        assert!(!Step::AddReps.open_first_set() && !Step::AddWeight.open_first_set());
    }

    #[test]
    fn set_1_three_reps_short_lightens_the_rest() {
        let p = planned("bench-press");
        let t = after_first_set(&p, &on(BACK, 70.0), &set_1(70.0, 5), Units::Metric).unwrap();
        let step = Step::AfterFirstSet { heavier: false };
        assert_eq!(
            t,
            Target {
                weight_kg: 67.5,
                reps: 8,
                step
            }
        );
        assert_eq!(
            t.reason(&p, Units::Metric),
            "Set 1 fell 3 or more reps short: about 5% lighter for the rest."
        );
    }

    #[test]
    fn set_1_four_reps_past_the_target_makes_the_rest_heavier() {
        let p = planned("bench-press");
        let t =
            after_first_set(&p, &on(Step::Climb, 70.0), &set_1(70.0, 12), Units::Metric).unwrap();
        let step = Step::AfterFirstSet { heavier: true };
        assert_eq!(
            t,
            Target {
                weight_kg: 72.5,
                reps: 8,
                step
            }
        );
        assert_eq!(
            t.reason(&p, Units::Metric),
            "Set 1 went 4 or more reps past the target: about 5% heavier for the rest."
        );
    }

    #[test]
    fn set_1_close_to_the_target_changes_nothing() {
        let p = planned("bench-press");
        for reps in [6, 11] {
            assert_eq!(
                after_first_set(&p, &on(BACK, 70.0), &set_1(70.0, reps), Units::Metric),
                None
            );
        }
    }

    #[test]
    fn set_1_changes_nothing_on_a_usual_day_or_at_another_weight() {
        let p = planned("bench-press");
        let usual = on(Step::AddReps, 70.0);
        assert_eq!(
            after_first_set(&p, &usual, &set_1(70.0, 4), Units::Metric),
            None
        );
        assert_eq!(
            after_first_set(&p, &on(BACK, 70.0), &set_1(72.5, 4), Units::Metric),
            None
        );
    }

    fn lb(weight: f32) -> f32 {
        Units::Imperial.to_kg(weight)
    }

    fn in_pounds() -> Athlete {
        Athlete {
            units: Units::Imperial,
            ..Athlete::default()
        }
    }

    /// The next target, in the athlete's unit.
    fn next(id: &str, history: &[WorkoutLog], athlete: &Athlete) -> (f32, u8, Step) {
        let t = next_target(&planned(id), history, athlete, soon(history));
        (athlete.units.from_kg(t.weight_kg), t.reps, t.step)
    }

    #[test]
    fn adds_5_lb() {
        let h = [session("bench-press", &[(lb(135.0), 10, Some(2)); 3])];
        assert_eq!(
            next("bench-press", &h, &in_pounds()),
            (140.0, 6, Step::AddWeight)
        );
        let p = planned("bench-press");
        let t = next_target(&p, &h, &in_pounds(), soon(&h));
        assert_eq!(
            t.describe(&p, Units::Imperial),
            "Target: 140 lb × 6. Up 5 lb: every set reached 10 last time."
        );
        assert_eq!(
            t.reason(&p, Units::Imperial),
            "Up 5 lb: every set reached 10 last time."
        );
    }

    #[test]
    fn two_steps_in_pounds() {
        let h = [session("bench-press", &[(lb(135.0), 10, Some(3)); 3])];
        assert_eq!(
            next("bench-press", &h, &in_pounds()),
            (145.0, 6, Step::Jump)
        );
    }

    #[test]
    fn adds_a_rep_in_pounds() {
        let h = [session("bench-press", &[(lb(135.0), 8, Some(2)); 3])];
        assert_eq!(
            next("bench-press", &h, &in_pounds()),
            (135.0, 9, Step::AddReps)
        );
    }

    #[test]
    fn ten_percent_off_in_pounds() {
        let short = session("bench-press", &[(lb(135.0), 5, Some(0)); 3]);
        assert_eq!(
            next("bench-press", &[short.clone(), short], &in_pounds()),
            (120.0, 6, Step::Reduce)
        );
    }

    #[test]
    fn a_kilogram_lift_after_switching() {
        let h = [session("bench-press", &[(60.0, 8, Some(2)); 3])];
        assert_eq!(
            next("bench-press", &h, &in_pounds()),
            (130.0, 9, Step::AddReps)
        );
        // The bar stays the bar.
        let h = [session("bench-press", &[(20.0, 8, Some(2)); 3])];
        assert_eq!(next("bench-press", &h, &in_pounds()).0, 45.0);
    }

    #[test]
    fn a_missed_lift_never_goes_up_after_switching() {
        let missed = |id, kg| session(id, &[(kg, 5, Some(0)); 3]);
        let repeats = [
            ("db-curl", 8.0, 15.0),
            ("cable-pushdown", 3.75, 5.0),
            ("bench-press", 62.5, 135.0),
            // Nothing is lighter than the bar.
            ("bench-press", 20.0, 45.0),
        ];
        for (id, kg, pounds) in repeats {
            assert_eq!(
                next(id, &[missed(id, kg)], &in_pounds()),
                (pounds, 6, Step::Repeat)
            );
        }
        let twice = |id, kg| next(id, &[missed(id, kg), missed(id, kg)], &in_pounds());
        assert_eq!(twice("db-curl", 8.0), (15.0, 6, Step::Repeat));
        assert_eq!(twice("bench-press", 62.5), (125.0, 6, Step::Reduce));
        // The other way: 20 lb is 9.1 kg.
        let h = [missed("db-curl", lb(20.0))];
        assert_eq!(next("db-curl", &h, &Athlete::default()).0, 8.0);
        // With no switch, a weight under the usual lightest stays.
        let h = [missed("db-curl", 1.0)];
        assert_eq!(next("db-curl", &h, &Athlete::default()).0, 1.0);
    }

    #[test]
    fn a_pound_lift_after_switching() {
        let h = [session("bench-press", &[(lb(135.0), 8, Some(2)); 3])];
        assert_eq!(
            next("bench-press", &h, &Athlete::default()),
            (60.0, 9, Step::AddReps)
        );
    }

    #[test]
    fn an_odd_weight_of_your_own_stays() {
        let h = [session("db-curl", &[(lb(12.5), 8, Some(2)); 3])];
        assert_eq!(next("db-curl", &h, &in_pounds()).0, 12.5);
        let h = [session("db-curl", &[(22.7, 8, Some(2)); 3])];
        assert_eq!(next("db-curl", &h, &Athlete::default()).0, 22.7);
    }

    #[test]
    fn a_first_guess_in_pounds() {
        let a = Athlete {
            units: Units::Imperial,
            ..man(80.0, Some(30))
        };
        let (weight, reps, step) = next("bench-press", &[], &a);
        assert_eq!((weight, reps), (80.0, 10));
        assert!(matches!(step, Step::Estimate(Basis::Body { age: true })));
    }

    #[test]
    fn after_a_switch_the_old_best_is_no_climb() {
        let h = [
            at(1, session("bench-press", &[(60.0, 8, Some(2)); 3])),
            at(2, session("bench-press", &[(lb(130.0), 8, Some(2)); 3])),
        ];
        assert_eq!(
            next("bench-press", &h, &in_pounds()),
            (130.0, 9, Step::AddReps)
        );
    }

    #[test]
    fn an_open_first_set_in_pounds() {
        let p = planned("bench-press");
        let offer = |reps| {
            let (target, first) = (on(Step::Climb, lb(140.0)), set_1(lb(140.0), reps));
            let t = after_first_set(&p, &target, &first, Units::Imperial).unwrap();
            Units::Imperial.from_kg(t.weight_kg)
        };
        assert_eq!((offer(12), offer(5)), (145.0, 135.0));
    }

    #[test]
    fn every_pound_target_can_be_loaded() {
        let last: Vec<f32> = (1..=80)
            .map(|i| lb(i as f32 * 5.0))
            .chain((1..=72).map(|i| i as f32 * 2.5))
            .collect();
        let day = 24 * 60 * 60 * 1000;
        let loaded = crate::catalog::CATALOG
            .iter()
            .filter(|e| e.load() != Load::Bodyweight);
        for ex in loaded {
            let p = planned(ex.id);
            for &kg in &last {
                for (reps, rir) in [5, 8, 10]
                    .into_iter()
                    .flat_map(|r| [0, 2, 3].map(|i| (r, i)))
                {
                    let w = session(ex.id, &[(kg, reps, Some(rir)); 3]);
                    for h in [vec![w.clone()], vec![w.clone(), w.clone()]] {
                        for days in [3, 21, 70] {
                            let t = next_target(&p, &h, &in_pounds(), days * day);
                            let weight = Units::Imperial.from_kg(t.weight_kg);
                            assert!(
                                weight > 0.0 && weight % 5.0 == 0.0,
                                "{}: {kg} kg × {reps} @ {rir}, {days} days: {weight} lb",
                                ex.id
                            );
                            let lifted = Units::Imperial.from_kg(kg);
                            assert!(
                                reps >= p.rep_min
                                    || weight <= lifted.max(lightest(ex, Units::Imperial)),
                                "{}: missed {lifted} lb, now {weight} lb",
                                ex.id
                            );
                        }
                    }
                }
            }
        }
    }
}
