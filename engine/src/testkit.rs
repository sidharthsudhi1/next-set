//! Sample athletes for tests and the coach eval, built with the engine itself
//! on a fixed date (Wednesday 9 December 2026, UTC), so the data is the same
//! on every run. Plain public code, so unit tests, `engine/tests/` and
//! `examples/` can all use it; the app never calls it, so its build leaves
//! it out.

use crate::catalog::{Load, exercise};
use crate::data::{AppData, Week};
use crate::program::{Settings, generate};
use crate::progression::next_target;
use crate::standards::Athlete;
use crate::units::Units;

pub const DAY: i64 = 24 * 60 * 60 * 1000;
/// Wednesday 9 December 2026, 18:00 UTC.
pub const NOW: i64 = 20_796 * DAY + 18 * 60 * 60 * 1000;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The week of `NOW`.
pub fn week() -> Week {
    let number = (NOW.div_euclid(DAY) + 3).div_euclid(7);
    Week {
        number,
        start_ms: (number * 7 - 3) * DAY,
    }
}

/// "9 Dec 2026" for a UTC timestamp.
pub fn date(ms: i64) -> String {
    // Days to civil date (Howard Hinnant's algorithm).
    let z = ms.div_euclid(DAY) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{d} {} {y}", MONTHS[(m - 1) as usize])
}

/// A starting weight for an exercise the athlete has never logged, on a step
/// of their unit.
fn first_kg(id: &str, units: Units) -> f32 {
    let table: [(&str, f32); 14] = [
        ("deadlift", 90.0),
        ("squat", 70.0),
        ("leg-press", 120.0),
        ("hip-thrust", 80.0),
        ("bench", 60.0),
        ("db-", 22.0),
        ("row", 50.0),
        ("pulldown", 50.0),
        ("press", 35.0),
        ("curl", 12.0),
        ("raise", 8.0),
        ("extension", 25.0),
        ("calf", 60.0),
        ("crunch", 30.0),
    ];
    let kg = table
        .iter()
        .find(|(k, _)| id.contains(k))
        .map_or(20.0, |&(_, kg)| kg);
    let step = units.step(exercise(id).map_or(Load::Stack, |e| e.load()));
    units.to_kg(units.loadable(kg, step))
}

/// Finishes the next session at `at_ms`, every set at the top of the range
/// minus two, 2 reps in reserve.
pub fn train(d: &mut AppData, at_ms: i64) {
    let wk = (at_ms.div_euclid(DAY) + 3).div_euclid(7);
    let changed = d.week_plan_now(wk).is_some_and(|w| !w.sessions.is_empty());
    let i = if changed { 0 } else { d.next_session };
    d.start_workout(i, at_ms, wk, None);
    let athlete = Athlete {
        units: d.settings.units,
        ..Athlete::default()
    };
    let Some(active) = d.active.as_mut() else {
        return;
    };
    active.warmed_up = true;
    for e in &mut active.exercises {
        let kg = first_kg(&e.planned.exercise_id, athlete.units);
        let reps = e.planned.rep_max.saturating_sub(2).max(e.planned.rep_min);
        // The first time, the athlete picks their own weight over any guess.
        let first = next_target(&e.planned, &d.logs, &athlete, at_ms)
            .step
            .first_time();
        for s in &mut e.sets {
            if first && !e.planned.exercise_id.contains("pull-up") {
                s.weight_kg = kg;
            }
            s.reps = reps;
            s.rir = Some(2);
            s.done = true;
        }
    }
    d.finish_workout(at_ms + 3_600_000);
}

/// Default settings (build muscle, 4 days, 60 minutes, full gym), in week 4
/// of a 6-week block, with `weeks` full weeks of training behind it and
/// `done` sessions so far this week (Monday, then Tuesday).
pub fn athlete(weeks: i64, done: usize) -> AppData {
    athlete_in(Units::Metric, weeks, done)
}

/// The same athlete, training in `units`.
pub fn athlete_in(units: Units, weeks: i64, done: usize) -> AppData {
    let settings = Settings {
        units,
        ..Settings::default()
    };
    let mut plan = generate(&settings);
    let w = week();
    plan.start_week = w.number - 3;
    let mut d = AppData {
        settings,
        plan: Some(plan),
        ..AppData::default()
    };
    let at = |monday: i64, day: i64| monday + day * DAY + 18 * 60 * 60 * 1000;
    for back in (1..=weeks).rev() {
        let monday = w.start_ms - back * 7 * DAY;
        for day in [0, 1, 3, 4] {
            train(&mut d, at(monday, day));
        }
    }
    for day in [0, 1].into_iter().take(done) {
        train(&mut d, at(w.start_ms, day));
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_is_wednesday_9_december_2026_in_the_week_from_monday_7() {
        assert_eq!(date(NOW), "9 Dec 2026");
        let w = week();
        assert_eq!(date(w.start_ms), "7 Dec 2026");
        assert!(w.start_ms <= NOW && NOW < w.start_ms + 7 * DAY);
    }

    #[test]
    fn an_athlete_trains_four_days_a_week_then_the_sessions_done_this_week() {
        let w = week();
        let d = athlete(3, 2);
        assert_eq!(d.logs.len(), 3 * 4 + 2);
        assert_eq!(
            d.logs.iter().filter(|l| l.started_ms >= w.start_ms).count(),
            2
        );
        assert_eq!(d.plan.as_ref().map(|p| p.start_week), Some(w.number - 3));
        assert_eq!(athlete(0, 1).logs.len(), 1);
    }
}
