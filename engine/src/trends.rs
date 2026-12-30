//! How training is going over weeks: each planned lift's estimated max, how
//! long since its last best, and the weekly work behind it. The coach reads
//! it, and the notices on the Coach tab come from it.

use crate::catalog::Muscle;
use crate::coach::name;
use crate::data::{AppData, Week};
use crate::log::{WorkoutLog, exercise_history};
use crate::volume::{fmt_sets, logged_volume, sets};
use std::fmt::Write;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// How far back a trend looks.
const WINDOW_MS: i64 = 8 * 7 * DAY_MS;
/// A longer gap starts the trend again: the app lowers the weights after it.
const BREAK_MS: i64 = 14 * DAY_MS;
/// Workouts in a row without a new best, and the time since it, that make a
/// stall. A lift trained twice a week gets three workouts in ten days, which
/// says little.
const STALL: usize = 3;
const STALL_MS: i64 = 14 * DAY_MS;
/// Full weeks averaged for the weekly work.
const WEEKS: i64 = 4;

/// One planned lift over the last 8 weeks, deload weeks left out.
#[derive(Clone, Debug, PartialEq)]
pub struct Trend {
    pub exercise_id: String,
    /// Estimated max in the first and the latest workout, in kg.
    pub first: f32,
    pub last: f32,
    pub workouts: usize,
    /// Workouts since the one that set the best.
    pub since_best: usize,
    /// No new best in at least 3 workouts and 2 weeks.
    pub stalled: bool,
}

/// The planned lifts with at least two workouts to compare, in plan order.
pub fn trends(d: &AppData, now_ms: i64) -> Vec<Trend> {
    let logs: Vec<WorkoutLog> = d
        .logs
        .iter()
        .filter(|w| !w.deload && w.started_ms >= now_ms - WINDOW_MS)
        .cloned()
        .collect();
    let mut ids: Vec<&str> = Vec::new();
    for pe in d
        .plan
        .iter()
        .flat_map(|p| &p.sessions)
        .flat_map(|s| &s.exercises)
    {
        if !ids.contains(&pe.exercise_id.as_str()) {
            ids.push(&pe.exercise_id);
        }
    }
    ids.into_iter()
        .filter_map(|id| {
            let mut history = exercise_history(&logs, id);
            history.retain(|h| h.e1rm > 0.0);
            let start = history
                .windows(2)
                .rposition(|w| w[1].started_ms - w[0].started_ms > BREAK_MS)
                .map_or(0, |i| i + 1);
            let history = &history[start..];
            let ([first, ..], [_, .., last]) = (history, history) else {
                return None;
            };
            let mut best = 0;
            for (i, h) in history.iter().enumerate() {
                if h.e1rm > history[best].e1rm + 0.01 {
                    best = i;
                }
            }
            let since_best = history.len() - 1 - best;
            Some(Trend {
                exercise_id: id.to_string(),
                first: first.e1rm,
                last: last.e1rm,
                workouts: history.len(),
                since_best,
                stalled: since_best >= STALL
                    && last.started_ms - history[best].started_ms >= STALL_MS,
            })
        })
        .collect()
}

/// One line per lift, such as "- Bench Press: 76 kg → 80 kg over 5 workouts".
pub fn lift_lines(out: &mut String, d: &AppData, now_ms: i64) {
    let list = trends(d, now_ms);
    if list.is_empty() {
        out.push_str("No planned lift has two workouts to compare in this time.\n");
    }
    let units = d.settings.units;
    let unit = units.weight();
    for t in list {
        let _ = writeln!(
            out,
            "- {}: {} {unit} → {} {unit} over {} workouts{}",
            name(&t.exercise_id),
            units.fmt_whole(t.first),
            units.fmt_whole(t.last),
            t.workouts,
            if t.stalled {
                format!(", no new best in the last {}", t.since_best)
            } else {
                String::new()
            }
        );
    }
}

/// Workouts a week, and the average hard sets per muscle, over the last full
/// weeks (up to 4, from the first workout on).
pub fn week_lines(out: &mut String, d: &AppData, week: Week) {
    const WEEK_MS: i64 = 7 * DAY_MS;
    let before = &d.logs[..d.logs.partition_point(|w| w.started_ms < week.start_ms)];
    let Some(first) = before.first() else {
        out.push_str("No full week of training yet.\n");
        return;
    };
    let trained = (week.start_ms - first.started_ms + WEEK_MS - 1) / WEEK_MS;
    let weeks = trained.clamp(1, WEEKS);
    let counts: Vec<String> = (1..=weeks)
        .rev()
        .map(|back| {
            let start = week.start_ms - back * WEEK_MS;
            before
                .iter()
                .filter(|w| (start..start + WEEK_MS).contains(&w.started_ms))
                .count()
                .to_string()
        })
        .collect();
    let _ = writeln!(
        out,
        "Workouts a week, oldest week first: {} (the plan has {}).",
        counts.join(", "),
        d.settings.days
    );
    let volume = logged_volume(before, week.start_ms - weeks * WEEK_MS);
    let per_muscle: Vec<String> = Muscle::ALL
        .iter()
        .map(|&m| {
            // To the nearest half, as sets are counted.
            let average = (sets(&volume, m) / weeks as f32 * 2.0).round() / 2.0;
            format!(
                "{} {} of {}",
                m.name(),
                fmt_sets(average),
                fmt_sets(d.settings.target(m))
            )
        })
        .collect();
    let _ = writeln!(
        out,
        "Average hard sets a week over them, against the target: {}.",
        per_muscle.join(", ")
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{DAY, NOW, athlete, train, week};

    /// Adds `kg` to every set of `id` in the workout at `i`.
    fn heavier(d: &mut AppData, i: usize, id: &str, kg: f32) {
        for e in &mut d.logs[i].exercises {
            if e.planned.exercise_id == id {
                e.sets.iter_mut().for_each(|s| s.weight_kg += kg);
            }
        }
    }

    fn squat(d: &AppData) -> Trend {
        trends(d, NOW)
            .into_iter()
            .find(|t| t.exercise_id == "back-squat")
            .expect("a squat trend")
    }

    #[test]
    fn a_lift_without_a_new_best_in_three_workouts_has_stalled() {
        // Lower A once a week, the first a deload: the same squat 4 times.
        let d = athlete(4, 2);
        let t = squat(&d);
        assert_eq!((t.workouts, t.since_best), (4, 3));
        assert!(t.stalled);
        // A better set in the third workout: only one since.
        let mut d = d;
        let third = 13;
        assert_eq!(d.logs[third].session_name, "Lower A");
        heavier(&mut d, third, "back-squat", 2.5);
        let t = squat(&d);
        assert_eq!(t.since_best, 1);
        assert!(!t.stalled);
    }

    #[test]
    fn a_lift_trained_twice_a_week_needs_two_weeks_to_stall() {
        // Leg extensions are in both lower sessions.
        let t = |d: &AppData| {
            trends(d, NOW)
                .into_iter()
                .find(|t| t.exercise_id == "leg-extension")
                .expect("a leg extension trend")
        };
        let d = athlete(2, 0);
        assert_eq!((t(&d).since_best, t(&d).stalled), (3, false));
        assert!(t(&athlete(3, 0)).stalled);
    }

    #[test]
    fn a_break_or_a_deload_does_not_count_as_a_stall() {
        let mut d = athlete(4, 2);
        for w in &mut d.logs[..12] {
            // The first two weeks were a month earlier.
            w.started_ms -= 28 * DAY;
        }
        assert_eq!(squat(&d).workouts, 2);
        let mut d = athlete(4, 2);
        d.logs[13].deload = true;
        assert_eq!(d.logs[13].session_name, "Lower A");
        assert_eq!(squat(&d).since_best, 2);
    }

    #[test]
    fn the_lines_give_each_lift_and_the_weekly_work() {
        let mut d = athlete(4, 2);
        heavier(&mut d, 17, "back-squat", 5.0);
        let mut out = String::new();
        lift_lines(&mut out, &d, NOW);
        assert!(
            out.contains("- Back Squat: 93 kg → 100 kg over 4 workouts\n"),
            "{out}"
        );
        assert!(
            out.contains(" workouts, no new best in the last 3\n"),
            "{out}"
        );
        // The first of the 4 weeks was a deload, with half the sets.
        let mut out = String::new();
        week_lines(&mut out, &d, week());
        assert!(
            out.starts_with(
                "Workouts a week, oldest week first: 4, 4, 4, 4 (the plan has 4).\nAverage hard sets a week over them, against the target: Chest 9 of 10, "
            ),
            "{out}"
        );
    }

    #[test]
    fn a_new_athlete_has_nothing_to_compare_and_weeks_start_at_the_first_workout() {
        let mut out = String::new();
        lift_lines(&mut out, &AppData::default(), NOW);
        week_lines(&mut out, &AppData::default(), week());
        assert_eq!(
            out,
            "No planned lift has two workouts to compare in this time.\nNo full week of training yet.\n"
        );
        let mut d = athlete(0, 0);
        train(&mut d, week().start_ms - 3 * DAY);
        let mut out = String::new();
        week_lines(&mut out, &d, week());
        assert!(
            out.starts_with("Workouts a week, oldest week first: 1 (the plan has 4)."),
            "{out}"
        );
    }
}
