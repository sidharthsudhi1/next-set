//! Everything the app stores, plus JSON backup and restore.

use crate::block::{BlockWeek, block_week};
use crate::body::{BodyEntry, Measure, series};
use crate::log::WorkoutLog;
use crate::memory::CoachMemory;
use crate::program::{Plan, Session, Settings};
use crate::standards::Athlete;
use serde::{Deserialize, Serialize};

pub const DATA_VERSION: u32 = 1;

/// A local week: its number (Mondays since 1970) and when it began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Week {
    pub number: i64,
    pub start_ms: i64,
}

/// The rest of one week, changed from the coach's chat. The usual plan
/// comes back the week after.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeekPlan {
    /// The local week it is for.
    pub week: i64,
    /// Sessions still to do, in order. Each one goes when it is finished.
    pub sessions: Vec<Session>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppData {
    /// Required, so a stray JSON file can't pass as an empty backup.
    pub version: u32,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub plan: Option<Plan>,
    /// Index of the session that comes next in the rotation.
    #[serde(default)]
    pub next_session: usize,
    #[serde(default)]
    pub logs: Vec<WorkoutLog>,
    /// The workout in progress, saved after every set so a reload loses nothing.
    #[serde(default)]
    pub active: Option<WorkoutLog>,
    #[serde(default)]
    pub last_backup_ms: Option<i64>,
    /// Coach notes and the chat archive.
    #[serde(default)]
    pub coach: CoachMemory,
    /// When settings, plan, rotation or the workout in progress last changed.
    /// Merging takes those from whichever copy changed last.
    #[serde(default)]
    pub updated_ms: i64,
    /// Start times of deleted workouts, so merging doesn't bring them back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deleted_logs: Vec<i64>,
    /// Bodyweight and measurements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body: Vec<BodyEntry>,
    /// This week's sessions, when the coach changed them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub week_plan: Option<WeekPlan>,
    /// What Undo puts back after the coach's latest change was applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<crate::change::Undo>,
}

impl Default for AppData {
    fn default() -> Self {
        Self {
            version: DATA_VERSION,
            settings: Settings::default(),
            plan: None,
            next_session: 0,
            logs: Vec::new(),
            active: None,
            last_backup_ms: None,
            coach: CoachMemory::default(),
            updated_ms: 0,
            deleted_logs: Vec::new(),
            body: Vec::new(),
            week_plan: None,
            undo: None,
        }
    }
}

impl AppData {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("app data always serialises")
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        let data: Self =
            serde_json::from_str(json).map_err(|e| format!("Not a Zero-One backup: {e}"))?;
        if data.version != DATA_VERSION {
            return Err(format!("Backup version {} is not supported.", data.version));
        }
        Ok(data)
    }

    /// The parts that merge by "changed last": when this text changes, the
    /// app stamps `updated_ms`. Settings picked and backups exported before
    /// the first plan don't count: a new phone would then win over the plan in
    /// the cloud.
    pub fn changed_last_key(&self) -> String {
        let settings = self.plan.as_ref().map(|_| &self.settings);
        serde_json::to_string(&(
            settings,
            &self.plan,
            self.next_session,
            &self.active,
            self.plan.as_ref().and(self.last_backup_ms),
            &self.week_plan,
        ))
        .expect("app data always serialises")
    }

    /// Where `this_week` falls in the plan's training block.
    pub fn block(&self, this_week: i64) -> Option<BlockWeek> {
        let plan = self.plan.as_ref()?;
        block_week(plan.start_week, this_week, self.settings.block_weeks)
    }

    /// Makes this week the deload week of the block.
    pub fn deload_now(&mut self, this_week: i64) {
        let weeks = i64::from(self.settings.block_weeks);
        if let Some(plan) = self.plan.as_mut() {
            plan.start_week = this_week - (weeks - 1);
        }
    }

    /// Starts a new block this week.
    pub fn new_block(&mut self, this_week: i64) {
        if let Some(plan) = self.plan.as_mut() {
            plan.start_week = this_week;
        }
    }

    /// The week's changed sessions, if the coach changed this week.
    pub fn week_plan_now(&self, this_week: i64) -> Option<&WeekPlan> {
        self.week_plan.as_ref().filter(|w| w.week == this_week)
    }

    /// The sessions to pick from now: the changed week's, while any are
    /// left, otherwise the plan's.
    pub fn sessions_now(&self, this_week: i64) -> &[Session] {
        match self.week_plan_now(this_week) {
            Some(w) if !w.sessions.is_empty() => &w.sessions,
            _ => self.plan.as_ref().map_or(&[], |p| &p.sessions),
        }
    }

    /// Starts session `session_index` of `sessions_now`.
    pub fn start_workout(
        &mut self,
        session_index: usize,
        now_ms: i64,
        this_week: i64,
        readiness: Option<crate::log::Readiness>,
    ) {
        // A change for an earlier week has run its course.
        if self.week_plan_now(this_week).is_none() {
            self.week_plan = None;
        }
        let deload = self.block(this_week).is_some_and(BlockWeek::deload);
        let Some(session) = self.sessions_now(this_week).get(session_index) else {
            return;
        };
        let athlete = self.athlete(now_ms);
        self.active = Some(WorkoutLog::start(
            session,
            session_index,
            &self.logs,
            &athlete,
            now_ms,
            readiness,
            deload,
        ));
    }

    /// Swaps `from` for `to` everywhere in the plan and a changed week, and
    /// in plans made later.
    pub fn swap_in_plan(&mut self, from: &str, to: &str) {
        let plan = self.plan.iter_mut().flat_map(|p| &mut p.sessions);
        let week = self.week_plan.iter_mut().flat_map(|w| &mut w.sessions);
        for pe in plan.chain(week).flat_map(|s| &mut s.exercises) {
            if pe.exercise_id == from {
                pe.exercise_id = to.to_string();
            }
        }
        self.settings.record_swap(from, to);
    }

    /// Swaps exercise `ei` of the workout in progress. With `for_good`, the
    /// plan's session uses the new exercise from now on too.
    pub fn swap_exercise(&mut self, ei: usize, exercise_id: &str, for_good: bool) {
        // The workout's start is clock enough for the athlete's age.
        let athlete = self.athlete(self.active.as_ref().map_or(0, |w| w.started_ms));
        let Some(w) = self.active.as_mut() else {
            return;
        };
        // The plan's own exercise, even after an earlier swap for today.
        let Some(plan_id) = w.exercises.get(ei).map(|e| {
            e.swapped_from
                .clone()
                .unwrap_or_else(|| e.planned.exercise_id.clone())
        }) else {
            return;
        };
        w.swap(ei, exercise_id, &self.logs, &athlete);
        if for_good {
            w.exercises[ei].swapped_from = None;
            self.swap_in_plan(&plan_id, exercise_id);
        }
    }

    /// Replaces a finished workout with an edited copy (matched by start
    /// time). Sets left at 0 reps are dropped; with none left, the workout goes.
    pub fn edit_log(&mut self, mut edited: WorkoutLog, now_ms: i64) {
        for e in &mut edited.exercises {
            e.sets.retain(|s| s.reps > 0);
        }
        edited.exercises.retain(|e| !e.sets.is_empty());
        if edited.exercises.is_empty() {
            self.delete_log(edited.started_ms);
            return;
        }
        if let Some(w) = self
            .logs
            .iter_mut()
            .find(|w| w.started_ms == edited.started_ms)
        {
            edited.edited_ms = now_ms;
            *w = edited;
        }
    }

    pub fn delete_log(&mut self, started_ms: i64) {
        let before = self.logs.len();
        self.logs.retain(|w| w.started_ms != started_ms);
        if self.logs.len() < before && !self.deleted_logs.contains(&started_ms) {
            self.deleted_logs.push(started_ms);
        }
    }

    /// The latest weigh-in, sex and age, for first guesses at weights.
    pub fn athlete(&self, now_ms: i64) -> Athlete {
        // Milliseconds in an average Gregorian year.
        const YEAR_MS: i64 = 31_556_952_000;
        let year = 1970 + now_ms.div_euclid(YEAR_MS);
        Athlete {
            bodyweight_kg: series(&self.body, Measure::Bodyweight)
                .last()
                .map(|e| e.value),
            sex: self.settings.sex,
            age: self
                .settings
                .born
                .and_then(|born| u8::try_from(year - i64::from(born)).ok())
                .filter(|age| (1..=120).contains(age)),
            units: self.settings.units,
        }
    }

    pub fn add_body(&mut self, entry: BodyEntry) {
        self.body.push(entry);
    }

    pub fn delete_body(&mut self, id: &str) {
        if let Some(e) = self.body.iter_mut().find(|e| e.id == id) {
            e.deleted = true;
        }
    }

    /// Saves completed sets to the log and moves the rotation on, or, in a
    /// changed week, crosses the session off the week.
    /// A workout with no completed sets is dropped and the rotation stays put.
    pub fn finish_workout(&mut self, now_ms: i64) {
        let Some(mut done) = self.active.take().and_then(WorkoutLog::finished) else {
            return;
        };
        done.ended_ms = now_ms;
        if let Some(week) = self.week_plan.as_mut()
            && week
                .sessions
                .get(done.session_index)
                .is_some_and(|s| s.name == done.session_name)
        {
            week.sessions.remove(done.session_index);
            self.logs.push(done);
            return;
        }
        let count = self.plan.as_ref().map_or(0, |p| p.sessions.len());
        if count > 0 {
            self.next_session = (done.session_index + 1) % count;
        }
        self.logs.push(done);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::generate;
    use crate::standards::{Athlete, Sex};
    use crate::units::Units;

    fn with_plan() -> AppData {
        let settings = Settings::default();
        let plan = generate(&settings);
        AppData {
            settings,
            plan: Some(plan),
            ..AppData::default()
        }
    }

    #[test]
    fn finishing_keeps_done_sets_and_advances_rotation() {
        let mut data = with_plan();
        data.start_workout(0, 1_000, 0, None);
        let first = &mut data.active.as_mut().unwrap().exercises[0].sets[0];
        first.weight_kg = 80.0;
        first.reps = 8;
        first.done = true;
        data.finish_workout(1_500);
        assert!(data.active.is_none());
        assert_eq!(data.logs.len(), 1);
        assert_eq!(data.logs[0].exercises.len(), 1);
        assert_eq!(data.logs[0].exercises[0].sets.len(), 1);
        assert_eq!(data.next_session, 1);
    }

    #[test]
    fn finishing_records_when_the_workout_ended() {
        let mut data = with_plan();
        data.start_workout(0, 1_000, 0, None);
        let first = &mut data.active.as_mut().unwrap().exercises[0].sets[0];
        first.reps = 8;
        first.done = true;
        let ended = 1_000 + 52 * 60_000 + 20_000;
        data.finish_workout(ended);
        assert_eq!(data.logs[0].ended_ms, ended);
        assert_eq!(data.logs[0].minutes(), Some(52));
    }

    #[test]
    fn empty_workout_is_dropped() {
        let mut data = with_plan();
        data.start_workout(2, 1_000, 0, None);
        data.finish_workout(1_500);
        assert!(data.logs.is_empty());
        assert_eq!(data.next_session, 0);
    }

    #[test]
    fn next_workout_starts_from_last_weight() {
        let mut data = with_plan();
        data.start_workout(0, 1_000, 0, None);
        let first = &mut data.active.as_mut().unwrap().exercises[0].sets[0];
        first.weight_kg = 82.5;
        first.reps = 8;
        first.done = true;
        data.finish_workout(1_500);
        // Same session again, so the same first exercise; ramp sets aside.
        data.start_workout(0, 2_000, 0, None);
        let sets = &data.active.unwrap().exercises[0].sets;
        assert_eq!(sets.iter().find(|s| s.counts()).unwrap().weight_kg, 82.5);
    }

    #[test]
    fn sets_start_on_target_and_a_rough_day_drops_one() {
        use crate::log::{Feel, Readiness};
        let mut data = with_plan();
        data.start_workout(0, 1_000, 0, None);
        let w = data.active.take().unwrap();
        let pe = &data.plan.as_ref().unwrap().sessions[0].exercises[0];
        assert_eq!(w.exercises[0].sets.len(), usize::from(pe.sets));
        // First time: reps start at the bottom of the range.
        assert!(w.exercises[0].sets.iter().all(|s| s.reps == pe.rep_min));

        let rough = Readiness {
            sleep: Feel::Poor,
            energy: Feel::Okay,
            soreness: Feel::Poor,
        };
        data.start_workout(0, 1_000, 0, Some(rough));
        let w = data.active.take().unwrap();
        assert_eq!(w.readiness, Some(rough));
        for (e, pe) in w
            .exercises
            .iter()
            .zip(&data.plan.as_ref().unwrap().sessions[0].exercises)
        {
            let want = if pe.sets > 2 { pe.sets - 1 } else { pe.sets };
            assert_eq!(e.sets.len(), usize::from(want));
            assert_eq!(e.planned.sets, want);
        }
        let one_poor = Readiness {
            sleep: Feel::Poor,
            energy: Feel::Good,
            soreness: Feel::Okay,
        };
        assert!(!one_poor.rough());
        assert_eq!(one_poor.sets(4), 4);
        assert!(one_poor.advice().is_none() && rough.advice().is_some());
    }

    #[test]
    fn swapping_today_only_leaves_the_plan_and_for_good_changes_it() {
        let mut data = with_plan();
        let old = data.plan.as_ref().unwrap().sessions[0].exercises[0]
            .exercise_id
            .clone();
        let alt = crate::catalog::alternatives(&old, &data.settings.equipment)[0].id;
        data.start_workout(0, 1_000, 0, None);
        data.swap_exercise(0, alt, false);
        let e = &data.active.as_ref().unwrap().exercises[0];
        assert_eq!(e.planned.exercise_id, alt);
        assert_eq!(e.sets.len(), usize::from(e.planned.sets));
        assert_eq!(
            data.plan.as_ref().unwrap().sessions[0].exercises[0].exercise_id,
            old
        );

        // A swap for good after one for today still replaces the plan's exercise.
        let alt2 = crate::catalog::alternatives(&old, &data.settings.equipment)[1].id;
        data.swap_exercise(0, alt2, true);
        assert_eq!(
            data.plan.as_ref().unwrap().sessions[0].exercises[0].exercise_id,
            alt2
        );
        assert_eq!(
            data.active.as_ref().unwrap().exercises[0].swapped_from,
            None
        );
        data.swap_exercise(0, alt, true);
        assert_eq!(
            data.plan.as_ref().unwrap().sessions[0].exercises[0].exercise_id,
            alt
        );
        // Nothing to swap without a workout in progress.
        data.active = None;
        data.swap_exercise(0, &old, true);
        assert_eq!(
            data.plan.as_ref().unwrap().sessions[0].exercises[0].exercise_id,
            alt
        );
    }

    #[test]
    fn backup_round_trips() {
        let mut data = with_plan();
        data.start_workout(0, 1_000, 0, None);
        let restored = AppData::from_json(&data.to_json()).unwrap();
        assert_eq!(restored, data);
    }

    #[test]
    fn backups_from_before_coach_memory_still_load() {
        let old = r#"{"version":1,"settings":{"goal":"Hypertrophy","days":4,"session_minutes":60,"weekly_sets":10,"equipment":[]},"plan":null,"next_session":0,"logs":[],"active":null,"last_backup_ms":null}"#;
        let data = AppData::from_json(old).unwrap();
        assert!(data.coach.notes.is_empty() && data.coach.chat.is_empty());
        assert_eq!(data.updated_ms, 0);
    }

    #[test]
    fn rejects_files_that_are_not_backups() {
        assert!(AppData::from_json("not json").is_err());
        assert!(AppData::from_json("{}").is_err());
        assert!(AppData::from_json(r#"{"version": 99}"#).is_err());
    }

    #[test]
    fn a_deload_week_halves_sets_lightens_the_load_and_does_not_steer_progression() {
        let mut data = with_plan();
        data.new_block(100);
        // A week of normal training, logged at 100 kg.
        data.start_workout(0, 1_000, 100, None);
        let w = data.active.as_mut().unwrap();
        assert!(!w.deload);
        let planned = w.exercises[0].planned.clone();
        for s in &mut w.exercises[0].sets {
            s.weight_kg = 100.0;
            s.reps = planned.rep_min;
            s.done = true;
        }
        data.finish_workout(1_500);

        data.deload_now(101);
        assert!(data.block(101).unwrap().deload());
        data.start_workout(0, 2_000, 101, None);
        let w = data.active.as_ref().unwrap();
        assert!(w.deload);
        let e = &w.exercises[0];
        // Ramp sets aside.
        let working: Vec<_> = e.sets.iter().filter(|s| s.counts()).collect();
        assert_eq!(usize::from(planned.sets.div_ceil(2)), working.len());
        assert_eq!(e.planned.rir_min, planned.rir_min + 2);
        // Next target would be 100 kg; the deload asks for 10% less on a real plate step.
        assert_eq!(working[0].weight_kg, 90.0);
        for s in &mut data.active.as_mut().unwrap().exercises[0].sets {
            s.done = true;
        }
        data.finish_workout(2_500);
        // After the deload, the next target ignores the lighter week.
        data.new_block(102);
        data.start_workout(0, 3_000, 102, None);
        let w = data.active.as_ref().unwrap();
        assert!(!w.deload);
        let sets = &w.exercises[0].sets;
        assert_eq!(sets.iter().find(|s| s.counts()).unwrap().weight_kg, 100.0);
    }

    #[test]
    fn editing_a_finished_workout_drops_empty_sets_and_deleting_leaves_a_marker() {
        let mut data = with_plan();
        data.start_workout(0, 1_000, 0, None);
        for s in &mut data.active.as_mut().unwrap().exercises[0].sets {
            s.weight_kg = 60.0;
            s.reps = 8;
            s.done = true;
        }
        data.finish_workout(1_500);
        let mut copy = data.logs[0].clone();
        copy.exercises[0].sets[0].weight_kg = 62.5;
        copy.exercises[0].sets[1].reps = 0;
        let sets = copy.exercises[0].sets.len();
        data.edit_log(copy, 5_000);
        let w = &data.logs[0];
        assert_eq!(w.edited_ms, 5_000);
        assert_eq!(w.exercises[0].sets.len(), sets - 1);
        assert_eq!(w.exercises[0].sets[0].weight_kg, 62.5);

        // Clearing every set deletes the workout.
        let mut empty = data.logs[0].clone();
        for s in &mut empty.exercises[0].sets {
            s.reps = 0;
        }
        data.edit_log(empty, 6_000);
        assert!(data.logs.is_empty());
        assert_eq!(data.deleted_logs, [1_000]);
        // Deleting something that isn't there leaves no marker.
        data.delete_log(42);
        assert_eq!(data.deleted_logs, [1_000]);
    }

    #[test]
    fn swapping_in_the_plan_changes_every_session_and_later_plans() {
        let mut data = with_plan();
        let first = data.plan.as_ref().unwrap().sessions[0].exercises[0]
            .exercise_id
            .clone();
        let alt = crate::catalog::alternatives(&first, &data.settings.equipment)[0].id;
        data.swap_in_plan(&first, alt);
        let plan = data.plan.as_ref().unwrap();
        assert!(
            plan.sessions
                .iter()
                .flat_map(|s| &s.exercises)
                .all(|pe| pe.exercise_id != first)
        );
        assert_eq!(
            data.settings.swaps.get(&first).map(String::as_str),
            Some(alt)
        );
        let again = crate::program::generate(&data.settings);
        assert!(
            again
                .sessions
                .iter()
                .flat_map(|s| &s.exercises)
                .all(|pe| pe.exercise_id != first)
        );
    }

    /// Noon UTC on 17 December 2026.
    const DEC_17_2026: i64 = 1_797_508_800_000;

    fn weigh_in(id: &str, at_ms: i64, kg: f32) -> BodyEntry {
        BodyEntry {
            id: id.into(),
            at_ms,
            measure: crate::body::Measure::Bodyweight,
            value: kg,
            deleted: false,
        }
    }

    #[test]
    fn the_athlete_is_the_latest_weigh_in_with_sex_and_age() {
        let mut d = AppData::default();
        assert_eq!(d.athlete(DEC_17_2026), Athlete::default());
        d.settings.sex = Some(Sex::Female);
        d.settings.born = Some(1990);
        d.add_body(weigh_in("a", 2, 68.0));
        d.add_body(weigh_in("b", 1, 70.0));
        d.add_body(weigh_in("c", 3, 90.0));
        d.delete_body("c");
        assert_eq!(
            d.athlete(DEC_17_2026),
            Athlete {
                bodyweight_kg: Some(68.0),
                sex: Some(Sex::Female),
                age: Some(36),
                units: Units::Metric,
            }
        );
        // A birth year that can't be right gives no age.
        d.settings.born = Some(2031);
        assert_eq!(d.athlete(DEC_17_2026).age, None);
    }

    #[test]
    fn sex_and_birth_year_are_saved_only_once_set() {
        let mut d = AppData::default();
        let json = d.to_json();
        assert!(!json.contains("sex") && !json.contains("born"), "{json}");
        d.settings.sex = Some(Sex::Male);
        d.settings.born = Some(1992);
        let back = AppData::from_json(&d.to_json()).unwrap();
        assert_eq!(back.settings.sex, Some(Sex::Male));
        assert_eq!(back.settings.born, Some(1992));
    }

    #[test]
    fn a_first_workout_starts_from_the_guessed_weights() {
        let mut d = with_plan();
        d.settings.sex = Some(Sex::Male);
        d.settings.born = Some(1996);
        d.add_body(weigh_in("a", 1, 80.0));
        d.start_workout(0, DEC_17_2026, 0, None);
        let w = d.active.as_ref().unwrap();
        let bench = w
            .exercises
            .iter()
            .find(|e| e.planned.exercise_id == "bench-press")
            .expect("upper A benches");
        // Ramp sets aside.
        let working = || bench.sets.iter().filter(|s| s.counts());
        assert!(working().all(|s| s.weight_kg == 37.5), "{bench:?}");
        assert!(working().all(|s| s.reps == bench.planned.rep_max));
    }

    #[test]
    fn settings_and_exports_before_the_first_plan_are_no_change() {
        // A new phone must not win over the plan in the cloud.
        fn change(s: &mut Settings) {
            s.units = Units::Imperial;
            s.sex = Some(Sex::Female);
            s.born = Some(1990);
            s.height_cm = Some(170.0);
        }
        let mut new_phone = AppData::default();
        let key = new_phone.changed_last_key();
        change(&mut new_phone.settings);
        new_phone.last_backup_ms = Some(1);
        assert_eq!(new_phone.changed_last_key(), key);

        let mut d = with_plan();
        let key = d.changed_last_key();
        change(&mut d.settings);
        assert_ne!(d.changed_last_key(), key);
        let key = d.changed_last_key();
        d.last_backup_ms = Some(1);
        assert_ne!(d.changed_last_key(), key);
    }

    #[test]
    fn units_are_left_out_when_metric() {
        let mut d = AppData::default();
        assert!(!d.to_json().contains("units"));
        assert_eq!(
            AppData::from_json(&d.to_json()).unwrap().settings.units,
            Units::Metric
        );
        d.settings.units = Units::Imperial;
        let back = AppData::from_json(&d.to_json()).unwrap();
        assert_eq!(back.athlete(0).units, Units::Imperial);
    }
}
