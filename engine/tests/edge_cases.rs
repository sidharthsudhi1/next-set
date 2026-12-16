//! Edge cases through the public API: backups, logging, history and volume.

use engine::catalog::Muscle;
use engine::data::AppData;
use engine::log::{
    ExerciseLog, SetLog, WorkoutLog, e1rm, exercise_history, fmt_kg, last_sets, logged_exercise_ids,
};
use engine::program::{PlannedExercise, Settings, generate};
use engine::volume::{fmt_sets, logged_volume, sets};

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

fn set(weight_kg: f32, reps: u8, rir: Option<u8>, done: bool) -> SetLog {
    SetLog {
        weight_kg,
        reps,
        rir,
        done,
        ..SetLog::default()
    }
}

fn workout(started_ms: i64, exercises: Vec<(&str, Vec<SetLog>)>) -> WorkoutLog {
    WorkoutLog {
        started_ms,
        session_index: 0,
        session_name: "Test".into(),
        exercises: exercises
            .into_iter()
            .map(|(id, sets)| ExerciseLog {
                planned: planned(id),
                sets,
                note: String::new(),
                swapped_from: None,
            })
            .collect(),
        readiness: None,
        deload: false,
        edited_ms: 0,
        warmed_up: false,
        ended_ms: 0,
    }
}

fn with_plan(days: u8) -> AppData {
    let settings = Settings {
        days,
        ..Settings::default()
    };
    AppData {
        plan: Some(generate(&settings)),
        settings,
        ..AppData::default()
    }
}

// ---- Backups ----

#[test]
fn minimal_backup_fills_defaults() {
    let data = AppData::from_json(r#"{"version":1}"#).unwrap();
    assert_eq!(data, AppData::default());
}

#[test]
fn unknown_fields_are_ignored() {
    assert!(AppData::from_json(r#"{"version":1,"from_the_future":[1,2,3]}"#).is_ok());
}

#[test]
fn malformed_backups_are_rejected() {
    for bad in [
        "",
        "null",
        "[]",
        r#"{"version":"1"}"#,
        r#"{"version":1,"logs":"none"}"#,
        r#"{"version":1,"next_session":-1}"#,
        r#"{"version":1,"settings":{"goal":"Cardio","days":3,"session_minutes":60,"weekly_sets":10,"equipment":[]}}"#,
        r#"{"version":1,"logs":[{"started_ms":0,"session_index":0,"session_name":"x","exercises":[{"planned":{"exercise_id":"bench-press","sets":3,"rep_min":6,"rep_max":10,"rir_min":1,"rir_max":3,"rest_s":120},"sets":[{"weight_kg":60,"reps":300,"rir":null,"done":true}]}]}]}"#,
        r#"{"version":1"#,
    ] {
        assert!(AppData::from_json(bad).is_err(), "accepted: {bad}");
    }
}

#[test]
fn backup_with_history_and_active_workout_round_trips() {
    let mut data = with_plan(5);
    for day in 0..5 {
        data.start_workout(day, i64::from(day as u8) * 86_400_000, 0, None);
        let w = data.active.as_mut().unwrap();
        for e in &mut w.exercises {
            for (i, s) in e.sets.iter_mut().enumerate() {
                *s = set(20.0 + i as f32 * 2.5, 8, Some(2), true);
            }
        }
        data.finish_workout(i64::from(day as u8) * 86_400_000 + 3_600_000);
    }
    data.start_workout(0, 10 * 86_400_000, 0, None);
    data.last_backup_ms = Some(123);
    assert_eq!(AppData::from_json(&data.to_json()).unwrap(), data);
}

// ---- Workout rotation ----

#[test]
fn rotation_wraps_after_the_last_session() {
    let mut data = with_plan(3);
    data.start_workout(2, 0, 0, None);
    data.active.as_mut().unwrap().exercises[0].sets[0] = set(50.0, 8, None, true);
    data.finish_workout(3_600_000);
    assert_eq!(data.next_session, 0);
}

#[test]
fn starting_a_missing_session_does_nothing() {
    let mut data = with_plan(2);
    data.start_workout(9, 0, 0, None);
    assert!(data.active.is_none());
    let mut empty = AppData::default();
    empty.start_workout(0, 0, 0, None);
    assert!(empty.active.is_none());
}

#[test]
fn finishing_with_nothing_active_does_nothing() {
    let mut data = with_plan(4);
    let before = data.clone();
    data.finish_workout(3_600_000);
    assert_eq!(data, before);
}

#[test]
fn finishing_after_the_plan_shrank_does_not_panic() {
    let mut data = with_plan(6);
    data.start_workout(5, 0, 0, None);
    data.active.as_mut().unwrap().exercises[0].sets[0] = set(40.0, 10, None, true);
    data.plan = Some(generate(&Settings {
        days: 2,
        ..Settings::default()
    }));
    data.finish_workout(3_600_000);
    assert_eq!(data.next_session, 0);
    assert_eq!(data.logs.len(), 1);
}

#[test]
fn unfinished_sets_are_not_logged() {
    let mut data = with_plan(4);
    data.start_workout(0, 0, 0, None);
    let w = data.active.as_mut().unwrap();
    w.exercises[0].sets[0] = set(60.0, 8, None, true);
    w.exercises[0].sets[1] = set(60.0, 8, None, false);
    w.exercises[1].sets[0] = set(0.0, 0, None, false);
    data.finish_workout(3_600_000);
    let log = &data.logs[0];
    assert_eq!(log.exercises.len(), 1);
    assert_eq!(log.exercises[0].sets.len(), 1);
}

// ---- History ----

#[test]
fn last_sets_comes_from_the_most_recent_workout() {
    let logs = [
        workout(1, vec![("bench-press", vec![set(60.0, 8, None, true)])]),
        workout(2, vec![("back-squat", vec![set(100.0, 5, None, true)])]),
        workout(3, vec![("bench-press", vec![set(65.0, 6, None, true)])]),
    ];
    assert_eq!(last_sets(&logs, "bench-press").unwrap()[0].weight_kg, 65.0);
    assert!(last_sets(&logs, "deadlift").is_none());
}

#[test]
fn best_set_is_highest_estimated_max_then_most_reps() {
    let logs = [
        workout(
            1,
            vec![(
                "bench-press",
                vec![set(60.0, 10, Some(0), true), set(70.0, 5, Some(0), true)],
            )],
        ),
        workout(
            2,
            vec![(
                "push-up",
                vec![set(0.0, 12, None, true), set(0.0, 15, None, true)],
            )],
        ),
    ];
    // 60 x 10 -> 80.0; 70 x 5 -> 81.7. The heavier set wins.
    assert_eq!(
        exercise_history(&logs, "bench-press")[0].best.weight_kg,
        70.0
    );
    let push = &exercise_history(&logs, "push-up")[0];
    assert_eq!((push.best.reps, push.e1rm), (15, 0.0));
}

#[test]
fn logged_ids_are_unique_and_most_recent_first() {
    let logs = [
        workout(1, vec![("bench-press", vec![]), ("back-squat", vec![])]),
        workout(2, vec![("deadlift", vec![]), ("bench-press", vec![])]),
    ];
    assert_eq!(
        logged_exercise_ids(&logs),
        ["deadlift", "bench-press", "back-squat"]
    );
}

#[test]
fn e1rm_ignores_empty_and_negative_sets() {
    assert_eq!(e1rm(&set(-10.0, 5, None, true)), 0.0);
    assert_eq!(e1rm(&set(100.0, 0, Some(3), true)), 0.0);
    assert!((e1rm(&set(100.0, 1, None, true)) - 103.333).abs() < 0.01);
}

// ---- Volume and formatting ----

#[test]
fn volume_window_includes_its_start_and_skips_unfinished_or_unknown() {
    let logs = [
        workout(999, vec![("bench-press", vec![set(60.0, 8, None, true)])]),
        workout(
            1_000,
            vec![(
                "bench-press",
                vec![set(60.0, 8, None, true), set(60.0, 8, None, false)],
            )],
        ),
        workout(
            1_001,
            vec![("not-an-exercise", vec![set(60.0, 8, None, true)])],
        ),
    ];
    let v = logged_volume(&logs, 1_000);
    assert_eq!(sets(&v, Muscle::Chest), 1.0);
    assert_eq!(v.values().sum::<f32>(), 2.0); // chest 1 + triceps 0.5 + shoulders 0.5
}

#[test]
fn number_formatting_rounds_sensibly() {
    assert_eq!(fmt_sets(9.95), "10");
    assert_eq!(fmt_sets(0.04), "0");
    assert_eq!(fmt_sets(12.25), "12.3");
    assert_eq!(fmt_kg(0.1 + 0.2), "0.3");
    assert_eq!(fmt_kg(62.499), "62.5");
    assert_eq!(fmt_kg(100.0), "100");
}
