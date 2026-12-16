//! Weekly volume, counted with the fractional method: a set counts fully for
//! its main muscle and half for each helper muscle (Pelland et al.).

use crate::catalog::{Exercise, Muscle, exercise};
use crate::log::WorkoutLog;
use crate::program::Session;
use std::collections::BTreeMap;

pub type Volume = BTreeMap<Muscle, f32>;

pub fn sets(volume: &Volume, muscle: Muscle) -> f32 {
    volume.get(&muscle).copied().unwrap_or(0.0)
}

fn add(volume: &mut Volume, ex: &Exercise, n: f32) {
    *volume.entry(ex.primary).or_default() += n;
    for &m in ex.secondary {
        *volume.entry(m).or_default() += n * 0.5;
    }
}

pub fn session_volume(session: &Session) -> Volume {
    let mut volume = Volume::new();
    for pe in &session.exercises {
        if let Some(ex) = exercise(&pe.exercise_id) {
            add(&mut volume, ex, f32::from(pe.sets));
        }
    }
    volume
}

pub fn plan_volume(sessions: &[Session]) -> Volume {
    let mut total = Volume::new();
    for session in sessions {
        for (m, n) in session_volume(session) {
            *total.entry(m).or_default() += n;
        }
    }
    total
}

/// Sessions per week that give a muscle at least one full set of work.
pub fn plan_frequency(sessions: &[Session]) -> BTreeMap<Muscle, u8> {
    let mut frequency = BTreeMap::new();
    for session in sessions {
        for (m, n) in session_volume(session) {
            if n >= 1.0 {
                *frequency.entry(m).or_insert(0) += 1;
            }
        }
    }
    frequency
}

/// Volume from completed sets in workouts started at or after `since_ms`.
/// Warm-ups don't count.
pub fn logged_volume(logs: &[WorkoutLog], since_ms: i64) -> Volume {
    let mut volume = Volume::new();
    for workout in logs.iter().filter(|w| w.started_ms >= since_ms) {
        for e in &workout.exercises {
            let done = e.sets.iter().filter(|s| s.done && s.counts()).count() as f32;
            if let Some(ex) = exercise(&e.planned.exercise_id) {
                add(&mut volume, ex, done);
            }
        }
    }
    volume
}

/// "10" for whole numbers, "8.5" otherwise.
pub fn fmt_sets(n: f32) -> String {
    let r = (n * 10.0).round() / 10.0;
    if r.fract() == 0.0 {
        format!("{r:.0}")
    } else {
        format!("{r:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::{ExerciseLog, SetLog};
    use crate::program::PlannedExercise;

    fn workout(started_ms: i64, exercise_id: &str, done_sets: usize) -> WorkoutLog {
        let planned = PlannedExercise {
            exercise_id: exercise_id.into(),
            sets: 3,
            rep_min: 6,
            rep_max: 10,
            rir_min: 1,
            rir_max: 3,
            rest_s: 120,
        };
        let set = SetLog {
            weight_kg: 60.0,
            reps: 8,
            rir: Some(2),
            done: true,
            ..SetLog::default()
        };
        WorkoutLog {
            started_ms,
            session_index: 0,
            session_name: "Full Body A".into(),
            exercises: vec![ExerciseLog {
                planned,
                sets: vec![set; done_sets],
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
    fn helpers_count_half() {
        let logs = [workout(1_000, "bench-press", 3)];
        let v = logged_volume(&logs, 0);
        assert_eq!(sets(&v, Muscle::Chest), 3.0);
        assert_eq!(sets(&v, Muscle::Triceps), 1.5);
        assert_eq!(sets(&v, Muscle::Back), 0.0);
    }

    #[test]
    fn only_recent_workouts_count() {
        let logs = [
            workout(1_000, "back-squat", 4),
            workout(9_000, "back-squat", 2),
        ];
        assert_eq!(sets(&logged_volume(&logs, 5_000), Muscle::Quads), 2.0);
    }

    #[test]
    fn formats_whole_and_half_sets() {
        assert_eq!(fmt_sets(10.0), "10");
        assert_eq!(fmt_sets(8.5), "8.5");
    }
}
