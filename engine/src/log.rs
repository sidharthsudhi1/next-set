//! Workout logging: starting a session, finishing it, and reading history.

use crate::block::{deload_dose, deload_kg};
use crate::catalog::{Load, exercise};
use crate::plates::ramp;
use crate::program::{PlannedExercise, Session};
use crate::progression::{Step, Target, after_first_set, next_target};
use crate::standards::Athlete;
use crate::units::Units;
use serde::{Deserialize, Serialize};

/// What a set is for. Only normal and failure sets steer progression;
/// warm-ups count for nothing but the session's progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SetKind {
    #[default]
    Normal,
    Warmup,
    /// A lighter set straight after a working set.
    Drop,
    /// Taken to failure on purpose.
    Failure,
}

impl SetKind {
    pub const ALL: [SetKind; 4] = [
        SetKind::Normal,
        SetKind::Warmup,
        SetKind::Drop,
        SetKind::Failure,
    ];

    pub fn is_normal(&self) -> bool {
        *self == SetKind::Normal
    }

    pub fn name(self) -> &'static str {
        match self {
            SetKind::Normal => "Working set",
            SetKind::Warmup => "Warm-up",
            SetKind::Drop => "Drop set",
            SetKind::Failure => "To failure",
        }
    }

    /// The letter shown in place of the set number.
    pub fn letter(self) -> Option<&'static str> {
        match self {
            SetKind::Normal => None,
            SetKind::Warmup => Some("W"),
            SetKind::Drop => Some("D"),
            SetKind::Failure => Some("F"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SetLog {
    pub weight_kg: f32,
    pub reps: u8,
    /// Reps in reserve: how many more reps were left in the tank.
    pub rir: Option<u8>,
    pub done: bool,
    #[serde(default, skip_serializing_if = "SetKind::is_normal")]
    pub kind: SetKind,
}

impl SetLog {
    /// Counts toward volume and records: anything but a warm-up.
    pub fn counts(&self) -> bool {
        self.kind != SetKind::Warmup
    }

    /// Steers progression: normal and failure sets.
    pub fn working(&self) -> bool {
        matches!(self.kind, SetKind::Normal | SetKind::Failure)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExerciseLog {
    pub planned: PlannedExercise,
    pub sets: Vec<SetLog>,
    /// The athlete's note for this exercise in this workout.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The plan's exercise, when this one was swapped in for today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swapped_from: Option<String>,
}

/// What an open set 1 showed: a weight for the sets still to do, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub weight_kg: f32,
    /// "Set 1: 3 reps short of the target."
    pub why: String,
}

impl ExerciseLog {
    /// Set 1: the first working set.
    fn set_1(&self) -> Option<usize> {
        self.sets.iter().position(|s| s.kind.is_normal())
    }

    /// While an open set 1 (`Step::open_first_set`) is still to do: how far
    /// to take it.
    pub fn open_set_note(&self, target: &Target) -> Option<&'static str> {
        let first = &self.sets[self.set_1()?];
        (target.step.open_first_set() && !first.done)
            .then_some("Set 1: as many reps as you can, stopping with about 2 left.")
    }

    /// After an open set 1 well off `target` (`after_first_set`): the weight
    /// for the working sets still to do. None once one of them is done, or
    /// when they all have that weight.
    pub fn first_set_offer(&self, target: &Target, units: Units) -> Option<Offer> {
        let i = self.set_1()?;
        let first = &self.sets[i];
        if !first.done {
            return None;
        }
        let t = after_first_set(&self.planned, target, first, units)?;
        let rest: Vec<&SetLog> = self.sets[i + 1..]
            .iter()
            .filter(|s| s.kind.is_normal())
            .collect();
        if rest.iter().any(|s| s.done) || rest.iter().all(|s| s.weight_kg == t.weight_kg) {
            return None;
        }
        let off = first.reps.abs_diff(target.reps);
        let why = if matches!(t.step, Step::AfterFirstSet { heavier: true }) {
            format!("Set 1: {off} reps past the target.")
        } else {
            format!("Set 1: {off} reps short of the target.")
        };
        Some(Offer {
            weight_kg: t.weight_kg,
            why,
        })
    }

    /// Drops the warm-ups still to do once a working set is done: they were
    /// skipped, and a warm-up after the work warms nothing up.
    pub fn skip_warm_ups(&mut self) {
        if self
            .sets
            .iter()
            .any(|s| s.done && s.kind != SetKind::Warmup)
        {
            self.sets.retain(|s| s.done || s.kind != SetKind::Warmup);
        }
    }

    /// Puts `kg` on the working sets still to do.
    pub fn use_weight(&mut self, kg: f32) {
        for s in self
            .sets
            .iter_mut()
            .filter(|s| s.kind.is_normal() && !s.done)
        {
            s.weight_kg = kg;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkoutLog {
    pub started_ms: i64,
    pub session_index: usize,
    pub session_name: String,
    pub exercises: Vec<ExerciseLog>,
    /// How the athlete felt before starting, when they said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readiness: Option<Readiness>,
    /// Done in a deload week: lighter on purpose, so progression skips it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deload: bool,
    /// When the athlete last edited it after finishing. Merging keeps the
    /// latest edit.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub edited_ms: i64,
    /// The general warm-up was marked done.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub warmed_up: bool,
    /// When Finish was tapped. 0 for a workout logged before end times were kept.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ended_ms: i64,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Feel {
    Poor,
    Okay,
    Good,
}

/// The three-tap check before a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Readiness {
    pub sleep: Feel,
    pub energy: Feel,
    /// Good means fresh, poor means very sore.
    pub soreness: Feel,
}

impl Readiness {
    /// Two or more answers are poor.
    pub fn rough(&self) -> bool {
        [self.sleep, self.energy, self.soreness]
            .iter()
            .filter(|f| **f == Feel::Poor)
            .count()
            >= 2
    }

    /// Planned sets for today: one fewer on a rough day, never below two.
    pub fn sets(&self, planned: u8) -> u8 {
        if self.rough() && planned > 2 {
            planned - 1
        } else {
            planned
        }
    }

    /// What changes today and why, for the workout screen.
    pub fn advice(&self) -> Option<&'static str> {
        self.rough().then_some(
            "Rough day: one set fewer on each exercise, same weights. Poor sleep and fatigue cut into repeated hard sets more than into strength itself, so the volume comes down, not the load.",
        )
    }
}

fn fresh_sets(
    pe: &PlannedExercise,
    history: &[WorkoutLog],
    athlete: &Athlete,
    count: u8,
    now_ms: i64,
) -> Vec<SetLog> {
    let t = next_target(pe, history, athlete, now_ms);
    vec![
        SetLog {
            weight_kg: t.weight_kg,
            reps: t.reps,
            ..SetLog::default()
        };
        usize::from(count)
    ]
}

fn barbell(exercise_id: &str) -> bool {
    exercise(exercise_id).is_some_and(|e| e.load() == Load::Barbell)
}

/// Warm-up sets climbing to the first working weight of `sets`, put first.
fn add_ramp(sets: &mut Vec<SetLog>, units: Units) {
    let work_kg = sets.first().map_or(0.0, |s| s.weight_kg);
    let warm = ramp(units.from_kg(work_kg), units.bar(), units.plates())
        .into_iter()
        .map(|(weight, reps)| SetLog {
            weight_kg: units.to_kg(weight),
            reps,
            kind: SetKind::Warmup,
            ..SetLog::default()
        });
    sets.splice(0..0, warm);
}

impl WorkoutLog {
    /// A fresh workout for `session`. Weights and reps start at the
    /// auto-progression target, so a set on target is one tap. A rough
    /// readiness check takes a set off each exercise. A deload week halves
    /// the sets, lightens the load and leaves more reps in reserve. The first
    /// barbell lift starts with ramp sets; one is enough.
    pub fn start(
        session: &Session,
        session_index: usize,
        history: &[WorkoutLog],
        athlete: &Athlete,
        now_ms: i64,
        readiness: Option<Readiness>,
        deload: bool,
    ) -> Self {
        let mut exercises: Vec<ExerciseLog> = session
            .exercises
            .iter()
            .map(|pe| {
                let mut planned = if deload { deload_dose(pe) } else { pe.clone() };
                if let Some(r) = readiness.filter(|_| !deload) {
                    planned.sets = r.sets(pe.sets);
                }
                let mut sets = fresh_sets(&planned, history, athlete, planned.sets, now_ms);
                if deload {
                    for s in &mut sets {
                        s.weight_kg = deload_kg(s.weight_kg, &pe.exercise_id, athlete.units);
                    }
                }
                ExerciseLog {
                    sets,
                    planned,
                    note: String::new(),
                    swapped_from: None,
                }
            })
            .collect();
        if let Some(e) = exercises
            .iter_mut()
            .find(|e| barbell(&e.planned.exercise_id))
        {
            add_ramp(&mut e.sets, athlete.units);
        }
        Self {
            started_ms: now_ms,
            session_index,
            session_name: session.name.clone(),
            exercises,
            readiness,
            deload,
            edited_ms: 0,
            warmed_up: false,
            ended_ms: 0,
        }
    }

    /// Swaps exercise `ei` for `exercise_id` with the same sets and reps,
    /// starting again from that exercise's own target.
    pub fn swap(
        &mut self,
        ei: usize,
        exercise_id: &str,
        history: &[WorkoutLog],
        athlete: &Athlete,
    ) {
        if let Some(e) = self.exercises.get_mut(ei) {
            let plan_id = e
                .swapped_from
                .take()
                .unwrap_or_else(|| e.planned.exercise_id.clone());
            e.swapped_from = (plan_id != exercise_id).then_some(plan_id);
            e.planned.exercise_id = exercise_id.to_string();
            let working = e.sets.iter().filter(|s| s.kind != SetKind::Warmup).count();
            let count = working.clamp(1, usize::from(u8::MAX)) as u8;
            e.sets = fresh_sets(&e.planned, history, athlete, count, self.started_ms);
        }
        // The ramp goes with the first barbell lift, unless another has one.
        let first = self
            .exercises
            .iter()
            .position(|e| barbell(&e.planned.exercise_id));
        let warm_elsewhere = self
            .exercises
            .iter()
            .enumerate()
            .any(|(i, e)| i != ei && e.sets.iter().any(|s| s.kind == SetKind::Warmup));
        if first == Some(ei) && !warm_elsewhere {
            add_ramp(&mut self.exercises[ei].sets, athlete.units);
        }
    }

    /// Moves exercise `from` to position `to`.
    pub fn move_exercise(&mut self, from: usize, to: usize) {
        if from < self.exercises.len() && to < self.exercises.len() {
            let e = self.exercises.remove(from);
            self.exercises.insert(to, e);
        }
    }

    /// The first exercise after `ei` with a set still to do.
    pub fn next_to_do(&self, ei: usize) -> Option<usize> {
        (ei + 1..self.exercises.len()).find(|&j| self.exercises[j].sets.iter().any(|s| !s.done))
    }

    /// "Later": moves exercise `ei` to just after the next one with a set
    /// still to do, and gives where that one is now, to open it.
    pub fn later(&mut self, ei: usize) -> Option<usize> {
        let next = self.next_to_do(ei)?;
        self.move_exercise(ei, next);
        Some(next - 1)
    }

    pub fn remove_exercise(&mut self, ei: usize) {
        if ei < self.exercises.len() {
            self.exercises.remove(ei);
        }
    }

    pub fn delete_set(&mut self, ei: usize, si: usize) {
        if let Some(e) = self.exercises.get_mut(ei)
            && si < e.sets.len()
        {
            e.sets.remove(si);
        }
    }

    /// Adds a set with the last set's weight and reps.
    pub fn add_set(&mut self, ei: usize) {
        if let Some(e) = self.exercises.get_mut(ei) {
            let set = e.sets.last().map_or_else(SetLog::default, |s| SetLog {
                weight_kg: s.weight_kg,
                reps: s.reps,
                ..SetLog::default()
            });
            e.sets.push(set);
        }
    }

    /// Keeps only completed sets. `None` if nothing was completed.
    /// Minutes from Start to Finish, warm-up included, to the nearest minute.
    /// None without an end time, or when the clock went back in between.
    pub fn minutes(&self) -> Option<i64> {
        let ms = self.ended_ms - self.started_ms;
        (self.ended_ms > 0 && ms >= 0).then_some((ms + 30_000) / 60_000)
    }

    pub fn finished(mut self) -> Option<Self> {
        for e in &mut self.exercises {
            e.sets.retain(|s| s.done);
        }
        self.exercises.retain(|e| !e.sets.is_empty());
        (!self.exercises.is_empty()).then_some(self)
    }
}

/// Sets from the most recent workout that included this exercise.
pub fn last_sets<'a>(history: &'a [WorkoutLog], exercise_id: &str) -> Option<&'a [SetLog]> {
    history
        .iter()
        .rev()
        .flat_map(|w| &w.exercises)
        .find(|e| e.planned.exercise_id == exercise_id)
        .map(|e| e.sets.as_slice())
}

/// Estimated one-rep max (Epley), counting reps in reserve as reps still available.
pub fn e1rm(set: &SetLog) -> f32 {
    if set.reps == 0 || set.weight_kg <= 0.0 {
        return 0.0;
    }
    let reps = f32::from(set.reps) + f32::from(set.rir.unwrap_or(0));
    set.weight_kg * (1.0 + reps / 30.0)
}

pub struct HistoryEntry {
    pub started_ms: i64,
    pub best: SetLog,
    pub e1rm: f32,
}

/// One entry per workout that included the exercise, oldest first.
/// Best set: highest estimated 1RM, then most reps (for bodyweight work).
pub fn exercise_history(history: &[WorkoutLog], exercise_id: &str) -> Vec<HistoryEntry> {
    history
        .iter()
        .filter_map(|w| {
            let e = w
                .exercises
                .iter()
                .find(|e| e.planned.exercise_id == exercise_id)?;
            let best = e
                .sets
                .iter()
                .filter(|s| s.counts())
                .max_by(|a, b| e1rm(a).total_cmp(&e1rm(b)).then(a.reps.cmp(&b.reps)))?;
            Some(HistoryEntry {
                started_ms: w.started_ms,
                best: best.clone(),
                e1rm: e1rm(best),
            })
        })
        .collect()
}

/// Total weight moved in completed sets: kg × reps. Warm-ups don't count.
pub fn volume_kg(workout: &WorkoutLog) -> f32 {
    workout
        .exercises
        .iter()
        .flat_map(|e| &e.sets)
        .filter(|s| s.done && s.counts())
        .map(|s| s.weight_kg * f32::from(s.reps))
        .sum()
}

/// Completed sets in a workout.
pub fn sets_done(workout: &WorkoutLog) -> usize {
    workout
        .exercises
        .iter()
        .flat_map(|e| &e.sets)
        .filter(|s| s.done)
        .count()
}

/// Exercises where `workout` beat every earlier estimated max, with the new best.
/// A first attempt sets no record, because there is nothing to beat yet.
pub fn personal_records(history: &[WorkoutLog], workout: &WorkoutLog) -> Vec<(String, f32)> {
    workout
        .exercises
        .iter()
        .filter_map(|e| {
            let id = &e.planned.exercise_id;
            let best = e
                .sets
                .iter()
                .filter(|s| s.done && s.counts())
                .map(e1rm)
                .fold(0.0, f32::max);
            let before = exercise_history(history, id)
                .iter()
                .map(|h| h.e1rm)
                .reduce(f32::max)?;
            (before > 0.0 && best > before + 0.01).then(|| (id.clone(), best))
        })
        .collect()
}

/// Rep counts shown with a best weight on each lift's page.
pub const RECORD_REPS: [u8; 4] = [1, 3, 5, 10];

/// Heaviest weight lifted for at least `reps` reps in one set (warm-ups
/// aside), and the first workout it happened in.
pub fn best_for_reps(history: &[WorkoutLog], exercise_id: &str, reps: u8) -> Option<(f32, i64)> {
    let mut best: Option<(f32, i64)> = None;
    for w in history {
        let top = w
            .exercises
            .iter()
            .filter(|e| e.planned.exercise_id == exercise_id)
            .flat_map(|e| &e.sets)
            .filter(|s| s.done && s.counts() && s.reps >= reps && s.weight_kg > 0.0)
            .map(|s| s.weight_kg)
            .reduce(f32::max);
        if let Some(kg) = top
            && best.is_none_or(|(b, _)| kg > b)
        {
            best = Some((kg, w.started_ms));
        }
    }
    best
}

/// Weeks in a row with at least one workout, counting back from `this_week`.
/// The current week can only add to the streak: it isn't broken until the week ends.
pub fn week_streak(weeks: &[i64], this_week: i64) -> u32 {
    let mut week = if weeks.contains(&this_week) {
        this_week
    } else {
        this_week - 1
    };
    let mut streak = 0;
    while weeks.contains(&week) {
        streak += 1;
        week -= 1;
    }
    streak
}

/// Exercise ids in the log, most recently trained first.
pub fn logged_exercise_ids(history: &[WorkoutLog]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for e in history.iter().rev().flat_map(|w| &w.exercises) {
        if !ids.contains(&e.planned.exercise_id) {
            ids.push(e.planned.exercise_id.clone());
        }
    }
    ids
}

/// "60" or "62.5".
pub fn fmt_kg(kg: f32) -> String {
    let r = (kg * 100.0).round() / 100.0;
    if r.fract() == 0.0 {
        format!("{r:.0}")
    } else {
        format!("{r}")
    }
}

/// "60 kg × 8" or "135 lb × 8", or "12 reps" for bodyweight sets.
pub fn fmt_set(set: &SetLog, units: Units) -> String {
    if set.weight_kg > 0.0 {
        format!("{} × {}", units.text(set.weight_kg), set.reps)
    } else {
        format!("{} reps", set.reps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plates::{BAR_KG, PLATES_KG, ramp};

    #[test]
    fn minutes_round_from_start_to_finish() {
        let json = r#"{"started_ms":0,"session_index":0,"session_name":"Upper A","exercises":[]}"#;
        let mut w: WorkoutLog = serde_json::from_str(json).unwrap();
        // Logged before end times were kept: no length to show.
        assert_eq!(w.ended_ms, 0);
        assert_eq!(w.minutes(), None);
        assert_eq!(serde_json::to_string(&w).unwrap(), json);
        w.started_ms = 1_000;
        w.ended_ms = 1_000 + 47 * 60_000 + 30_000;
        assert_eq!(w.minutes(), Some(48));
        w.ended_ms = 1_000 + 47 * 60_000 + 29_999;
        assert_eq!(w.minutes(), Some(47));
        // A phone clock set back mid-workout.
        w.ended_ms = 500;
        assert_eq!(w.minutes(), None);
    }

    fn set(weight_kg: f32, reps: u8, rir: Option<u8>) -> SetLog {
        SetLog {
            weight_kg,
            reps,
            rir,
            done: true,
            ..SetLog::default()
        }
    }

    #[test]
    fn e1rm_counts_reps_in_reserve() {
        assert!((e1rm(&set(100.0, 5, Some(0))) - 116.666_67).abs() < 0.01);
        assert!((e1rm(&set(100.0, 5, Some(2))) - 123.333_33).abs() < 0.01);
        assert_eq!(e1rm(&set(0.0, 12, None)), 0.0);
    }

    fn workout(id: &str, sets: Vec<SetLog>) -> WorkoutLog {
        WorkoutLog {
            started_ms: 0,
            session_index: 0,
            session_name: "Upper A".into(),
            exercises: vec![ExerciseLog {
                planned: PlannedExercise {
                    exercise_id: id.into(),
                    sets: 3,
                    rep_min: 6,
                    rep_max: 10,
                    rir_min: 1,
                    rir_max: 3,
                    rest_s: 120,
                },
                sets,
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

    #[test]
    fn volume_and_set_count_skip_unfinished_sets() {
        let mut undone = set(100.0, 5, None);
        undone.done = false;
        let w = workout(
            "bench-press",
            vec![set(60.0, 10, None), set(0.0, 15, None), undone],
        );
        assert_eq!(volume_kg(&w), 600.0);
        assert_eq!(sets_done(&w), 2);
    }

    #[test]
    fn records_need_an_earlier_best_to_beat() {
        let old = vec![workout("bench-press", vec![set(60.0, 8, Some(2))])];
        let better = workout("bench-press", vec![set(62.5, 8, Some(2))]);
        let same = workout("bench-press", vec![set(60.0, 8, Some(2))]);
        let new_lift = workout("back-squat", vec![set(100.0, 5, None)]);
        let records = personal_records(&old, &better);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].0, "bench-press");
        assert!((records[0].1 - e1rm(&set(62.5, 8, Some(2)))).abs() < 0.01);
        assert!(personal_records(&old, &same).is_empty());
        assert!(personal_records(&old, &new_lift).is_empty());
        // Bodyweight sets have no estimated max, so they never count as records.
        let pushups = vec![workout("push-up", vec![set(0.0, 10, None)])];
        assert!(
            personal_records(&pushups, &workout("push-up", vec![set(0.0, 20, None)])).is_empty()
        );
    }

    #[test]
    fn streak_counts_back_from_this_week_or_last() {
        assert_eq!(week_streak(&[], 10), 0);
        assert_eq!(week_streak(&[8, 9, 10], 10), 3);
        // Nothing yet this week: last week's run still counts.
        assert_eq!(week_streak(&[7, 8, 9], 10), 3);
        // A missed week ends the streak.
        assert_eq!(week_streak(&[5, 6, 8, 10], 10), 1);
        assert_eq!(week_streak(&[6, 7], 10), 0);
    }

    #[test]
    fn warmups_count_for_nothing_but_drop_sets_add_volume() {
        let mut warm = set(100.0, 5, Some(0));
        warm.kind = SetKind::Warmup;
        let mut drop = set(40.0, 10, Some(0));
        drop.kind = SetKind::Drop;
        let w = workout(
            "bench-press",
            vec![warm.clone(), set(60.0, 8, Some(2)), drop],
        );
        assert_eq!(volume_kg(&w), 60.0 * 8.0 + 40.0 * 10.0);
        assert_eq!(sets_done(&w), 3);
        // The heavy warm-up isn't the best set.
        assert_eq!(
            exercise_history(std::slice::from_ref(&w), "bench-press")[0]
                .best
                .weight_kg,
            60.0
        );
        let before = workout("bench-press", vec![set(60.0, 8, Some(2))]);
        let now = workout("bench-press", vec![warm, set(60.0, 8, Some(2))]);
        assert!(personal_records(&[before], &now).is_empty());
    }

    #[test]
    fn normal_sets_and_empty_notes_keep_the_stored_format() {
        let w = workout("bench-press", vec![set(60.0, 8, None)]);
        let json = serde_json::to_string(&w).unwrap();
        assert!(!json.contains("kind") && !json.contains("note") && !json.contains("readiness"));
        let mut warm = set(20.0, 10, None);
        warm.kind = SetKind::Warmup;
        assert!(
            serde_json::to_string(&warm)
                .unwrap()
                .contains(r#""kind":"warmup""#)
        );
    }

    #[test]
    fn editing_a_workout_in_progress() {
        let mut w = workout("bench-press", vec![set(60.0, 8, None), set(60.0, 7, None)]);
        w.exercises.push(ExerciseLog {
            note: String::new(),
            swapped_from: None,
            ..workout("db-curl", vec![set(12.0, 10, None)])
                .exercises
                .remove(0)
        });
        w.add_set(0);
        assert_eq!(w.exercises[0].sets.len(), 3);
        assert_eq!(
            (
                w.exercises[0].sets[2].weight_kg,
                w.exercises[0].sets[2].reps
            ),
            (60.0, 7)
        );
        assert!(!w.exercises[0].sets[2].done);
        w.delete_set(0, 0);
        w.delete_set(0, 9);
        assert_eq!(w.exercises[0].sets.len(), 2);
        w.move_exercise(1, 0);
        assert_eq!(w.exercises[0].planned.exercise_id, "db-curl");
        w.move_exercise(0, 5);
        assert_eq!(w.exercises[0].planned.exercise_id, "db-curl");
        w.swap(0, "cable-curl", &[], &Athlete::default());
        assert_eq!(w.exercises[0].planned.exercise_id, "cable-curl");
        assert_eq!(w.exercises[0].swapped_from.as_deref(), Some("db-curl"));
        w.swap(0, "barbell-curl", &[], &Athlete::default());
        assert_eq!(w.exercises[0].swapped_from.as_deref(), Some("db-curl"));
        w.swap(0, "db-curl", &[], &Athlete::default());
        assert_eq!(w.exercises[0].swapped_from, None);
        w.swap(0, "cable-curl", &[], &Athlete::default());
        // A first attempt: no weight yet, reps at the bottom of the range.
        assert_eq!(
            (
                w.exercises[0].sets[0].weight_kg,
                w.exercises[0].sets[0].reps
            ),
            (0.0, 6)
        );
        w.remove_exercise(0);
        w.remove_exercise(3);
        assert_eq!(w.exercises.len(), 1);
    }

    /// A curl, then the bench at 100 kg × 8 and the row at 60 kg × 8, last
    /// done a week before `WEEK`.
    const WEEK: i64 = 7 * 24 * 3600 * 1000;
    fn ramp_session() -> (Session, Vec<WorkoutLog>) {
        let mut last = workout("db-curl", vec![set(12.0, 8, Some(2)); 3]);
        for (id, kg) in [("bench-press", 100.0), ("barbell-row", 60.0)] {
            let e = workout(id, vec![set(kg, 8, Some(2)); 3])
                .exercises
                .remove(0);
            last.exercises.push(e);
        }
        let session = Session {
            name: "Upper A".into(),
            exercises: last.exercises.iter().map(|e| e.planned.clone()).collect(),
        };
        (session, vec![last])
    }

    fn kinds(e: &ExerciseLog) -> Vec<(f32, u8, SetKind)> {
        e.sets
            .iter()
            .map(|s| (s.weight_kg, s.reps, s.kind))
            .collect()
    }

    fn warm_ups(e: &ExerciseLog) -> Vec<(f32, u8)> {
        e.sets
            .iter()
            .filter(|s| s.kind == SetKind::Warmup)
            .map(|s| (s.weight_kg, s.reps))
            .collect()
    }

    #[test]
    fn the_first_barbell_lift_starts_with_a_ramp() {
        let (session, history) = ramp_session();
        let a = Athlete::default();
        let w = WorkoutLog::start(&session, 0, &history, &a, WEEK, None, false);
        // The curl isn't a barbell lift; the bench is the first; the row
        // starts warm.
        assert!(warm_ups(&w.exercises[0]).is_empty());
        let bench = kinds(&w.exercises[1]);
        assert_eq!(
            bench[..3],
            [
                (20.0, 8, SetKind::Warmup),
                (50.0, 5, SetKind::Warmup),
                (80.0, 2, SetKind::Warmup)
            ]
        );
        assert_eq!(bench.len(), 6);
        assert!(bench[3..].iter().all(|s| s.0 == 100.0 && s.2.is_normal()));
        assert!(w.exercises[1].sets.iter().all(|s| !s.done));
        assert!(warm_ups(&w.exercises[2]).is_empty());

        // A deload ramps to its lighter weight.
        let d = WorkoutLog::start(&session, 0, &history, &a, WEEK, None, true);
        let work = d.exercises[1].sets.last().unwrap().weight_kg;
        assert!(work < 100.0);
        assert_eq!(warm_ups(&d.exercises[1]), ramp(work, BAR_KG, &PLATES_KG));

        // A first time on the lift has no weight yet, so no ramp.
        let w = WorkoutLog::start(&session, 0, &[], &a, WEEK, None, false);
        assert!(w.exercises.iter().all(|e| warm_ups(e).is_empty()));
    }

    #[test]
    fn ramp_sets_count_toward_no_volume_record_or_progression() {
        let (session, history) = ramp_session();
        let a = Athlete::default();
        let mut w = WorkoutLog::start(&session, 0, &history, &a, WEEK, None, false);
        for s in w.exercises.iter_mut().flat_map(|e| &mut e.sets) {
            s.done = true;
        }
        let mut cold = w.clone();
        cold.exercises[1].sets.retain(|s| s.kind != SetKind::Warmup);
        assert_ne!(w, cold);
        let with = |x: &WorkoutLog| [history.clone(), vec![x.clone()]].concat();
        let bench = &session.exercises[1];
        assert_eq!(
            next_target(bench, &with(&w), &a, 2 * WEEK),
            next_target(bench, &with(&cold), &a, 2 * WEEK)
        );
        assert_eq!(
            crate::volume::logged_volume(&with(&w), 0),
            crate::volume::logged_volume(&with(&cold), 0)
        );
        assert_eq!(volume_kg(&w), volume_kg(&cold));
        assert_eq!(
            personal_records(&history, &w),
            personal_records(&history, &cold)
        );
        for reps in RECORD_REPS {
            assert_eq!(
                best_for_reps(&with(&w), "bench-press", reps),
                best_for_reps(&with(&cold), "bench-press", reps)
            );
        }
    }

    #[test]
    fn a_session_in_pounds_ramps_from_a_45_lb_bar() {
        let lb = |w: f32| Units::Imperial.to_kg(w);
        let (session, mut history) = ramp_session();
        for s in &mut history[0].exercises[1].sets {
            s.weight_kg = lb(135.0);
        }
        let a = Athlete {
            units: Units::Imperial,
            ..Athlete::default()
        };
        let w = WorkoutLog::start(&session, 0, &history, &a, WEEK, None, false);
        assert_eq!(
            warm_ups(&w.exercises[1]),
            [(lb(45.0), 8), (lb(95.0), 3), (lb(115.0), 2)]
        );
    }

    #[test]
    fn warm_ups_left_for_a_working_set_are_dropped() {
        let (session, history) = ramp_session();
        let a = Athlete::default();
        let mut w = WorkoutLog::start(&session, 0, &history, &a, WEEK, None, false);
        let e = &mut w.exercises[1];
        // The bar, done: nothing skipped yet.
        e.sets[0].done = true;
        e.skip_warm_ups();
        assert_eq!(e.sets.len(), 6);
        // Set 1 before 50 kg × 5 and 80 kg × 2: those warm-ups were skipped.
        e.sets[3].done = true;
        e.skip_warm_ups();
        assert_eq!(
            kinds(e),
            [
                (20.0, 8, SetKind::Warmup),
                (100.0, 9, SetKind::Normal),
                (100.0, 9, SetKind::Normal),
                (100.0, 9, SetKind::Normal)
            ]
        );
        assert_eq!(e.sets.iter().filter(|s| s.done).count(), 2);
    }

    #[test]
    fn a_swap_keeps_the_working_sets_and_ramps_only_the_first_barbell_lift() {
        let (session, history) = ramp_session();
        let a = Athlete::default();
        let mut w = WorkoutLog::start(&session, 0, &history, &a, WEEK, None, false);
        // To dumbbells: no ramp, and the 3 working sets stay 3.
        w.swap(1, "db-bench-press", &history, &a);
        assert_eq!(w.exercises[1].sets.len(), 3);
        assert!(warm_ups(&w.exercises[1]).is_empty());
        // Back to the bar: the first barbell lift again, so the ramp too.
        w.swap(1, "bench-press", &history, &a);
        assert_eq!(warm_ups(&w.exercises[1]), [(20.0, 8), (50.0, 5), (80.0, 2)]);
        assert_eq!(w.exercises[1].sets.len(), 6);
        // A barbell curl first: the bench already has the ramp, so one is enough.
        w.swap(0, "barbell-curl", &history, &a);
        assert!(warm_ups(&w.exercises[0]).is_empty());
        assert_eq!(w.exercises[0].sets.len(), 3);
    }

    /// "Later": the station is taken, so the open exercise goes after the
    /// next one with a set still to do, and that one opens.
    #[test]
    fn later_puts_an_exercise_after_the_next_one_still_to_do() {
        let ex = |id: &str, done: bool| {
            let mut s = set(60.0, 8, None);
            s.done = done;
            workout(id, vec![s.clone(), s]).exercises.remove(0)
        };
        let mut w = workout("bench-press", vec![]);
        w.exercises = vec![
            ex("bench-press", false),
            ex("barbell-row", true),
            ex("db-curl", false),
            ex("cable-fly", false),
        ];
        let order = |w: &WorkoutLog| {
            w.exercises
                .iter()
                .map(|e| e.planned.exercise_id.clone())
                .collect::<Vec<_>>()
        };
        // The row is done, so the bench goes after the curl, which opens.
        assert_eq!(w.next_to_do(0), Some(2));
        assert_eq!(w.later(0), Some(1));
        assert_eq!(
            order(&w),
            ["barbell-row", "db-curl", "bench-press", "cable-fly"]
        );
        // Its sets go with it, done or not.
        w.exercises[2].sets[0].done = true;
        assert_eq!(w.later(2), Some(2));
        assert_eq!(
            order(&w),
            ["barbell-row", "db-curl", "cable-fly", "bench-press"]
        );
        assert!(w.exercises[3].sets[0].done);
        // Nothing after it still to do: no Later, and nothing moves.
        assert_eq!(w.next_to_do(3), None);
        assert_eq!(w.later(3), None);
        assert_eq!(w.later(9), None);
        assert_eq!(
            order(&w),
            ["barbell-row", "db-curl", "cable-fly", "bench-press"]
        );
    }

    /// Bench press after 10 weeks off: 70 kg × 8, set 1 open; three sets to do.
    fn back_on_bench() -> (ExerciseLog, Target) {
        let mut e = workout("bench-press", vec![]).exercises.remove(0);
        e.sets = vec![
            SetLog {
                weight_kg: 70.0,
                reps: 8,
                ..SetLog::default()
            };
            3
        ];
        let t = Target {
            weight_kg: 70.0,
            reps: 8,
            step: Step::Comeback {
                weeks: 10,
                lighter_pct: 13,
            },
        };
        (e, t)
    }

    fn log_set_1(e: &mut ExerciseLog, si: usize, reps: u8) {
        e.sets[si].reps = reps;
        e.sets[si].done = true;
    }

    #[test]
    fn an_open_set_1_says_so_until_it_is_done() {
        let (mut e, t) = back_on_bench();
        let note = Some("Set 1: as many reps as you can, stopping with about 2 left.");
        assert_eq!(e.open_set_note(&t), note);
        // A usual day: no open set.
        let usual = Target {
            step: Step::AddReps,
            ..t
        };
        assert_eq!(e.open_set_note(&usual), None);
        // Set 1 is the first working set, after any warm-up.
        e.sets[0].kind = SetKind::Warmup;
        e.sets[0].done = true;
        assert_eq!(e.open_set_note(&t), note);
        log_set_1(&mut e, 1, 8);
        assert_eq!(e.open_set_note(&t), None);
    }

    #[test]
    fn set_1_well_off_the_target_offers_a_weight_for_the_rest() {
        let (mut e, t) = back_on_bench();
        assert_eq!(e.first_set_offer(&t, Units::Metric), None);
        log_set_1(&mut e, 0, 5);
        assert_eq!(
            e.first_set_offer(&t, Units::Metric),
            Some(Offer {
                weight_kg: 67.5,
                why: "Set 1: 3 reps short of the target.".into()
            })
        );
        log_set_1(&mut e, 0, 12);
        assert_eq!(
            e.first_set_offer(&t, Units::Metric),
            Some(Offer {
                weight_kg: 72.5,
                why: "Set 1: 4 reps past the target.".into()
            })
        );
        log_set_1(&mut e, 0, 6);
        assert_eq!(e.first_set_offer(&t, Units::Metric), None);
        let usual = Target {
            step: Step::AddReps,
            ..t
        };
        log_set_1(&mut e, 0, 5);
        assert_eq!(e.first_set_offer(&usual, Units::Metric), None);
    }

    #[test]
    fn the_offer_ends_once_used_or_once_set_2_is_done() {
        let (mut e, t) = back_on_bench();
        log_set_1(&mut e, 0, 5);
        e.sets.push(SetLog {
            weight_kg: 50.0,
            kind: SetKind::Drop,
            ..SetLog::default()
        });
        e.use_weight(67.5);
        let kg: Vec<f32> = e.sets.iter().map(|s| s.weight_kg).collect();
        // Set 1 stays as lifted, and a drop set keeps its own weight.
        assert_eq!(kg, [70.0, 67.5, 67.5, 50.0]);
        assert!(e.sets.iter().all(|s| s.kind != SetKind::Warmup));
        assert_eq!(e.first_set_offer(&t, Units::Metric), None);

        let (mut e, t) = back_on_bench();
        log_set_1(&mut e, 0, 5);
        log_set_1(&mut e, 1, 8);
        assert_eq!(e.first_set_offer(&t, Units::Metric), None);
    }

    #[test]
    fn formats_weights_and_sets() {
        assert_eq!(fmt_kg(60.0), "60");
        assert_eq!(fmt_kg(62.5), "62.5");
        assert_eq!(fmt_set(&set(60.0, 8, None), Units::Metric), "60 kg × 8");
        assert_eq!(fmt_set(&set(0.0, 12, None), Units::Metric), "12 reps");
        let lb = set(Units::Imperial.to_kg(135.0), 8, None);
        assert_eq!(fmt_set(&lb, Units::Imperial), "135 lb × 8");
    }

    #[test]
    fn best_for_reps_takes_the_heaviest_set_with_enough_reps() {
        let w = |ms: i64, sets: Vec<SetLog>| WorkoutLog {
            started_ms: ms,
            session_index: 0,
            session_name: "A".into(),
            exercises: vec![ExerciseLog {
                planned: PlannedExercise {
                    exercise_id: "bench-press".into(),
                    sets: 3,
                    rep_min: 3,
                    rep_max: 6,
                    rir_min: 1,
                    rir_max: 3,
                    rest_s: 180,
                },
                sets,
                note: String::new(),
                swapped_from: None,
            }],
            readiness: None,
            deload: false,
            edited_ms: 0,
            warmed_up: false,
            ended_ms: 0,
        };
        let warm = SetLog {
            kind: SetKind::Warmup,
            ..set(200.0, 12, None)
        };
        let history = [
            w(1, vec![set(100.0, 5, None), set(80.0, 10, None), warm]),
            w(2, vec![set(110.0, 3, None), set(100.0, 6, None)]),
        ];
        let best = |reps| best_for_reps(&history, "bench-press", reps);
        assert_eq!(best(1), Some((110.0, 2)));
        assert_eq!(best(3), Some((110.0, 2)));
        // 100 kg for 5 first happened in workout 1; matching it later is no record.
        assert_eq!(best(5), Some((100.0, 1)));
        assert_eq!(best(10), Some((80.0, 1)));
        assert_eq!(best(11), None);
        assert_eq!(best_for_reps(&history, "deadlift", 1), None);
    }
}
