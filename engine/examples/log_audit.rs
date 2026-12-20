//! Reads a Next Set backup file and prints how its workouts went against the
//! app's targets. It checks gap 10 in the feature plan: does one more rep a
//! session outrun real strength, so that sets keep falling short?
//!
//!     cargo run -p engine --example log_audit -- path/to/next-set-backup.json
//!
//! It only reads the file and prints counts: it writes and sends nothing.
//! Keep the backup and what this prints out of the repository.
//!
//! Each workout's targets are worked out again from the workouts before it,
//! with today's rules, so a workout logged under older rules is judged by
//! the current ones. A set counts toward "short of target" only when it was
//! done at the target weight: a set someone made heavier says nothing about
//! the rule. The feature simulator's "Missed target" column predicts the same
//! share (`cargo run --release -p engine --example feature_sim rir`).

use engine::data::AppData;
use engine::log::WorkoutLog;
use engine::progression::{Step, next_target};
use std::collections::BTreeMap;

#[derive(Debug, Default, PartialEq)]
struct Audit {
    /// Working sets done, outside deload weeks.
    sets: u32,
    /// Of those, sets on an exercise done for the first time.
    first_time: u32,
    /// Sets after the first time, done at the target weight.
    at_target: u32,
    /// Of those, sets with fewer reps than the target.
    short: u32,
    /// Of those, sets below the bottom of the rep range.
    below_range: u32,
    rir_zero: u32,
    rir_blank: u32,
    /// How often each step set an exercise's target.
    steps: BTreeMap<&'static str, u32>,
}

fn step_name(step: &Step) -> &'static str {
    match step {
        Step::Start | Step::Estimate(_) => "first time",
        Step::AddWeight => "add weight",
        Step::AddReps => "add reps",
        Step::Hold => "hold",
        Step::Repeat => "repeat",
        Step::Reduce => "reduce",
        Step::Climb => "climb",
        Step::Jump => "two steps",
        Step::Comeback { .. } => "comeback",
        Step::Lighter | Step::Heavier => "after the first set",
    }
}

fn audit(data: &AppData) -> Audit {
    let mut logs: Vec<&WorkoutLog> = data.logs.iter().collect();
    logs.sort_by_key(|w| w.started_ms);
    let mut a = Audit::default();
    for (i, w) in logs.iter().enumerate() {
        if w.deload {
            continue;
        }
        let before: Vec<WorkoutLog> = logs[..i].iter().map(|w| (*w).clone()).collect();
        let athlete = data.athlete(w.started_ms);
        for e in &w.exercises {
            let target = next_target(&e.planned, &before, &athlete, w.started_ms);
            let sets: Vec<_> = e.sets.iter().filter(|s| s.done && s.working()).collect();
            if sets.is_empty() {
                continue;
            }
            *a.steps.entry(step_name(&target.step)).or_default() += 1;
            for s in sets {
                a.sets += 1;
                a.rir_zero += u32::from(s.rir == Some(0));
                a.rir_blank += u32::from(s.rir.is_none());
                if target.step.first_time() {
                    a.first_time += 1;
                } else if s.weight_kg == target.weight_kg {
                    a.at_target += 1;
                    a.short += u32::from(s.reps < target.reps);
                    a.below_range += u32::from(s.reps < e.planned.rep_min);
                }
            }
        }
    }
    a
}

fn share(part: u32, whole: u32) -> String {
    if whole == 0 {
        "-".into()
    } else {
        format!("{:.0}%", 100.0 * f64::from(part) / f64::from(whole))
    }
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: log_audit <backup.json>");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let data = AppData::from_json(&json).unwrap_or_else(|e| panic!("{e}"));
    let a = audit(&data);
    println!(
        "{} workouts, {} working sets outside deloads.",
        data.logs.len(),
        a.sets
    );
    println!(
        "{} sets were at the target weight after an exercise's first time ({} of all sets).",
        a.at_target,
        share(a.at_target, a.sets)
    );
    println!(
        "Short of the target reps: {} (the simulator predicts about 42% with RIR left blank, 24% with RIR logged).",
        share(a.short, a.at_target)
    );
    println!(
        "Below the rep range: {}.",
        share(a.below_range, a.at_target)
    );
    println!(
        "RIR logged as 0: {}. RIR left blank: {}.",
        share(a.rir_zero, a.sets),
        share(a.rir_blank, a.sets)
    );
    let total: u32 = a.steps.values().sum();
    let steps: Vec<String> = a
        .steps
        .iter()
        .map(|(name, n)| format!("{name} {}", share(*n, total)))
        .collect();
    println!("Targets by step: {}.", steps.join(", "));
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::log::SetLog;
    use engine::testkit;

    #[test]
    fn a_set_short_of_its_target_is_counted() {
        let mut d = testkit::athlete(0, 0);
        let pe = d.plan.as_ref().unwrap().sessions[0].exercises[0].clone();
        let set = |reps| SetLog {
            weight_kg: 50.0,
            reps,
            rir: Some(2),
            done: true,
            ..SetLog::default()
        };
        let workout = |ms, reps| WorkoutLog {
            started_ms: ms,
            session_index: 0,
            session_name: "Upper A".into(),
            exercises: vec![engine::log::ExerciseLog {
                planned: pe.clone(),
                sets: vec![set(reps); 2],
                note: String::new(),
                swapped_from: None,
            }],
            readiness: None,
            deload: false,
            edited_ms: 0,
            warmed_up: false,
            ended_ms: 0,
        };
        // The second workout's target is one more rep than the first's.
        d.logs = vec![
            workout(testkit::NOW - 3 * testkit::DAY, pe.rep_min),
            workout(testkit::NOW, pe.rep_min),
        ];
        let a = audit(&d);
        assert_eq!(a.sets, 4);
        assert_eq!(a.first_time, 2);
        assert_eq!((a.at_target, a.short, a.below_range), (2, 2, 0));
        assert_eq!(a.steps.get("add reps"), Some(&1));
    }

    #[test]
    fn deloads_and_warm_ups_are_left_out() {
        let mut d = testkit::athlete(2, 0);
        let all = audit(&d).sets;
        d.logs[0].deload = true;
        let without = audit(&d).sets;
        assert!(without < all);
        for e in &mut d.logs[1].exercises {
            for s in &mut e.sets {
                s.kind = engine::log::SetKind::Warmup;
            }
        }
        assert!(audit(&d).sets < without);
    }
}
