//! What the AI coach gets to see: the athlete's settings, the rules, the plan
//! with this session's targets, the last 7 days and recent workouts, as plain
//! text. Built here so it is tested natively and stays in step with the rules.

use crate::aim::Aim;
use crate::block::DELOAD_ADVICE;
use crate::body::{Measure, series};
use crate::catalog::{Muscle, exercise};
use crate::data::{AppData, Week};
use crate::goal_card::{goal_card, not_advised};
use crate::log::{
    Feel, SetKind, SetLog, WorkoutLog, exercise_history, fmt_kg, logged_exercise_ids,
};
use crate::program::{PlannedExercise, Session, Split, fmt_rest};
use crate::progression::next_target;
use crate::standards::Athlete;
use crate::units::Units;
use crate::volume::{fmt_sets, logged_volume, sets};
use std::borrow::Cow;
use std::fmt::Write;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// Workouts described set by set; older ones still count in the trends.
const RECENT: usize = 5;
/// Latest entries per body measurement.
const BODY_ENTRIES: usize = 6;
/// Keeps the request well inside the proxy's limit.
pub const MAX_CHARS: usize = 20_000;

/// The evidence rules the app follows, as the coach should state them, for an
/// athlete who trains in kilograms. `rules` has them for either unit.
pub const RULES: &str = "\
- Train every muscle at least twice a week (ACSM 2026).
- 10 to 20 hard sets per muscle per week; gains flatten past roughly 12 to 20 (Pelland et al.).
- End sets 0 to 3 reps short of failure; failure is not required (Refalo 2023).
- Strength goal: heavy main lifts, 3 sets of 3 to 6 reps (ACSM 2026), 3 minutes rest (ACSM 2009).
- Rest at least 90 seconds between sets (Singer 2024).
- Weekly volume counts a set fully for its main muscle and half for each helper muscle.
- Progression: one more rep each session inside the rep range; once every set reaches the top \
with reps in reserve, add the smallest load step (2.5 kg, or the next dumbbell), or two steps, at most \
10% heavier, when every set was logged at the most reps in reserve planned; below a weight lifted in \
the last 16 weeks (breaks past 4 weeks not counted), about 5% heavier each session back up to it; about 10% lighter after missing the \
bottom of the range twice in a row (ACSM 2009, Graham and Cleather 2021). Only the first, freshest \
set's reps in reserve can hold the weight back, and only once, since lifters guess about one rep fewer than they \
have (Halperin et al. 2022).
- Back after 2+ weeks off a lift: the same weight; past 4 weeks, 1.5% lighter a week past the third (2.25% \
from 65), at most 35% (Bosquet et al. 2013). After a break or on a climb, set 1 is open, to about 2 reps left; \
3+ reps short or 4+ past the target, the app offers the rest about 5% lighter or heavier.
- Warm-up sets don't count toward volume, records or progression; drop sets count toward volume only.
- Every workout starts with a general warm-up of about 8 minutes: 5 minutes of easy cardio, then up to \
three full-range moves for the day's lifts, no long held stretches; warming up improved performance in 79% \
of measures (Fradkin et al. 2010), and cardio, then dynamic moves, is advised (Behm 2011).
- Rough day (two of sleep, energy and soreness poor before a session): one set fewer on each exercise, \
same weights (the app's choice); too little sleep lowers strength (Knowles et al. 2018).
- Training blocks: the last week of each block is a deload with half the sets, about 10% lighter and \
2 more reps in reserve, on the usual days; athletes deload about every 5.6 weeks (Rogerson et al. 2024). \
Deload workouts don't steer progression.
- Focus muscles aim 4 weekly sets higher, up to 20. Spared joints leave out the exercises that load them most.";

/// `RULES` with the load step in the athlete's unit.
pub fn rules(units: Units) -> Cow<'static, str> {
    match units {
        Units::Metric => RULES.into(),
        Units::Imperial => RULES
            .replace("(2.5 kg, or the next dumbbell)", "(5 lb)")
            .into(),
    }
}

fn dose(pe: &PlannedExercise) -> String {
    format!(
        "{} sets of {} to {} reps, {} to {} in reserve, rest {}",
        pe.sets,
        pe.rep_min,
        pe.rep_max,
        pe.rir_min,
        pe.rir_max,
        fmt_rest(pe.rest_s)
    )
}

pub(crate) fn name(id: &str) -> &'static str {
    exercise(id).map_or("Unknown exercise", |e| e.name)
}

fn feel(f: Feel) -> &'static str {
    match f {
        Feel::Poor => "poor",
        Feel::Okay => "okay",
        Feel::Good => "good",
    }
}

fn session_lines(
    out: &mut String,
    session: &Session,
    d: &AppData,
    athlete: &Athlete,
    now_ms: i64,
    label: &str,
) {
    let _ = writeln!(out, "{}{label}:", session.name);
    for pe in &session.exercises {
        let target = next_target(pe, &d.logs, athlete, now_ms).describe(pe, athlete.units);
        let _ = writeln!(out, "- {}: {} [{target}]", name(&pe.exercise_id), dose(pe));
    }
}

/// What is done and what is left this week, and the sessions if the coach
/// changed them.
fn this_week(
    out: &mut String,
    d: &AppData,
    athlete: &Athlete,
    now_ms: i64,
    week: Week,
    date: &dyn Fn(i64) -> String,
) {
    out.push_str("\n## This week (since Monday)\n");
    let done: Vec<String> = d
        .logs
        .iter()
        .filter(|w| w.started_ms >= week.start_ms)
        .map(|w| format!("{} ({})", w.session_name, date(w.started_ms)))
        .collect();
    if done.is_empty() {
        out.push_str("Done: nothing yet.\n");
    } else {
        let _ = writeln!(out, "Done: {}.", done.join(", "));
    }
    let left = d.left_this_week(week);
    if d.week_plan_now(week.number).is_some() {
        out.push_str(
            "Changed for the rest of this week only; the usual plan comes back next week. Sessions left:\n",
        );
        if left.is_empty() {
            out.push_str("None, this week's sessions are done.\n");
        }
        for session in &left {
            session_lines(out, session, d, athlete, now_ms, "");
        }
    } else if left.is_empty() {
        out.push_str("Left in the usual plan: none, this week's sessions are done.\n");
    } else {
        let names: Vec<&str> = left.iter().map(|s| s.name.as_str()).collect();
        let _ = writeln!(out, "Left in the usual plan: {}.", names.join(", "));
    }
}

/// For each exercise in the plan, the ones that can stand in for it.
fn swap_options(out: &mut String, d: &AppData) {
    let plan = d.plan.iter().flat_map(|p| &p.sessions);
    let week = d.week_plan.iter().flat_map(|w| &w.sessions);
    let mut seen: Vec<&str> = Vec::new();
    let mut lines = Vec::new();
    for pe in plan.chain(week).flat_map(|s| &s.exercises) {
        let id = pe.exercise_id.as_str();
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let options: Vec<&str> = d.swap_options(id).into_iter().map(|e| e.name).collect();
        if !options.is_empty() {
            lines.push(format!("- {}: {}", name(id), options.join(", ")));
        }
    }
    if !lines.is_empty() {
        let _ = writeln!(
            out,
            "\n## Swap options (same movement, suit the equipment and spared joints)\n{}",
            lines.join("\n")
        );
    }
}

/// One logged set: "70 kg x 8 (2 in reserve)".
pub(crate) fn set_text(s: &SetLog, units: Units) -> String {
    let lift = if s.weight_kg > 0.0 {
        format!("{} x {}", units.text(s.weight_kg), s.reps)
    } else {
        format!("{} reps", s.reps)
    };
    let mut tags = Vec::new();
    match s.kind {
        // The coach never sees warm-ups: they count for nothing.
        SetKind::Normal | SetKind::Warmup => {}
        SetKind::Drop => tags.push("drop set".to_string()),
        SetKind::Failure => tags.push("to failure".to_string()),
    }
    if let Some(r) = s.rir {
        tags.push(format!("{r} in reserve"));
    }
    if tags.is_empty() {
        lift
    } else {
        format!("{lift} ({})", tags.join(", "))
    }
}

pub(crate) fn workout_lines(
    out: &mut String,
    w: &WorkoutLog,
    units: Units,
    date: &dyn Fn(i64) -> String,
) {
    let _ = writeln!(
        out,
        "{}, {}{}:",
        date(w.started_ms),
        w.session_name,
        if w.deload { " (deload week)" } else { "" }
    );
    if let Some(r) = w.readiness {
        let _ = writeln!(
            out,
            "Before: sleep {}, energy {}, freshness {}{}",
            feel(r.sleep),
            feel(r.energy),
            feel(r.soreness),
            if r.rough() {
                " (rough day: one set fewer per exercise)"
            } else {
                ""
            }
        );
    }
    for e in &w.exercises {
        // Warm-ups count for nothing, so they're left out.
        let sets = e
            .sets
            .iter()
            .filter(|s| s.done && s.counts())
            .map(|s| set_text(s, units))
            .collect::<Vec<_>>();
        if !sets.is_empty() {
            let _ = writeln!(
                out,
                "- {}: {}",
                name(&e.planned.exercise_id),
                sets.join(", ")
            );
            if !e.note.is_empty() {
                let _ = writeln!(out, "  Athlete's note: {}", e.note);
            }
        }
    }
}

/// Today's date, the settings and the training block.
pub(crate) fn header(
    out: &mut String,
    d: &AppData,
    now_ms: i64,
    week: Week,
    date: &dyn Fn(i64) -> String,
) {
    let s = &d.settings;
    let goal = s.aim().phrase();
    let equipment = s.equipment.iter().map(|e| e.name()).collect::<Vec<_>>();
    let _ = writeln!(out, "Today: {}", date(now_ms));
    let _ = writeln!(
        out,
        "Settings: goal {goal}; {} days a week; {} minute sessions; target {} hard sets per muscle a week; equipment: {}.",
        s.days,
        s.session_minutes,
        s.weekly_sets,
        if equipment.is_empty() {
            "bodyweight only".to_string()
        } else {
            equipment.join(", ")
        }
    );
    if s.units == Units::Imperial {
        out.push_str("Weights are in pounds.\n");
    }
    if let Some(line) = goal_line(d, now_ms, date) {
        let _ = writeln!(out, "{line}");
    }
    if s.split != Split::Auto {
        let _ = writeln!(out, "Split: {}.", s.split.name());
    }
    let names = |m: &[&str]| m.join(", ");
    if !s.focus.is_empty() {
        let focus: Vec<&str> = s.focus.iter().map(|m| m.name()).collect();
        let _ = writeln!(out, "Focus muscles (higher target): {}.", names(&focus));
    }
    if !s.spare.is_empty() {
        let spare: Vec<&str> = s.spare.iter().map(|j| j.name()).collect();
        let _ = writeln!(out, "Joints to spare: {}.", names(&spare));
    }
    if let Some(line) = block_line(d, week) {
        let _ = writeln!(out, "{line}");
    }
}

/// How the goal is going, as Progress shows it, and what the coach may say
/// about it. `None` for the goals without a card.
fn goal_line(d: &AppData, now_ms: i64, date: &dyn Fn(i64) -> String) -> Option<String> {
    let card = goal_card(d, now_ms, date)?;
    let number = card.number.map(|(n, what)| format!("{n}, {what}."));
    let parts = [
        number,
        card.line,
        Some(format!("{}.", card.lifts.trim_end_matches('.'))),
    ];
    let so_far = parts.into_iter().flatten().collect::<Vec<_>>().join(" ");
    let advice = match d.settings.aim() {
        Aim::LoseWeight if not_advised(d, now_ms).is_some() => {
            "Say so when asked about weight, and give no pace, target or advice on losing weight beyond seeing a doctor."
        }
        Aim::LoseWeight => {
            "This goal trains exactly like build muscle: lifting helps keep muscle while dieting (Sardeli et al. 2018), \
            and strength gains hold up while muscle gains shrink (Murphy and Koehler 2022). In a study of 24 athletes, \
            both groups kept their lean mass: the one losing about 0.7% of bodyweight a week gained some, and the one \
            losing about 1% gained none (Garthe et al. 2011). That is the only study here on how fast to lose weight: \
            quote it as it stands or give no rate, and don't turn it into a weight. The pace above is measured from \
            weigh-ins; no target weight or rate has been set, by the app or the athlete. The app doesn't plan food: give no calorie numbers or diets."
        }
        _ => {
            "This goal trains exactly like build muscle: looking toned means more muscle, less fat, or both, and light \
            and heavy weights build similar muscle when sets go to failure (Lopez et al. 2021). The app doesn't plan food: give no calorie \
            numbers or diets."
        }
    };
    Some(format!("Goal so far: {so_far} {advice}"))
}

/// "Training block: week 4 of 6; week 6 is the deload.", when there's a block.
pub(crate) fn block_line(d: &AppData, week: Week) -> Option<String> {
    d.block(week.number).map(|b| {
        format!(
            "Training block: week {} of {}{}",
            b.week,
            b.weeks,
            if b.deload() {
                format!(", the deload week. {DELOAD_ADVICE}")
            } else {
                format!("; week {} is the deload.", b.weeks)
            }
        )
    })
}

/// The workouts of the last 7 days, and per muscle the hard sets against
/// the weekly target and the sessions against 2.
pub(crate) fn last_7_days(out: &mut String, d: &AppData, now_ms: i64) {
    let since = now_ms - 7 * DAY_MS;
    let workouts = d.logs.iter().filter(|w| w.started_ms >= since).count();
    let _ = writeln!(
        out,
        "\n## Last 7 days\n{workouts} workouts. Hard sets against the weekly target, and sessions (target 2), per muscle:"
    );
    muscle_lines(out, d, since);
}

/// Per muscle, the hard sets since `since` against the weekly target, and
/// the sessions against 2.
pub(crate) fn muscle_lines(out: &mut String, d: &AppData, since: i64) {
    let workouts: Vec<&WorkoutLog> = d.logs.iter().filter(|w| w.started_ms >= since).collect();
    let volume = logged_volume(&d.logs, since);
    for m in Muscle::ALL {
        // A session counts for a muscle when it got at least one full set.
        let sessions = workouts
            .iter()
            .filter(|w| sets(&logged_volume(std::slice::from_ref(*w), 0), m) >= 1.0)
            .count();
        let _ = writeln!(
            out,
            "- {}: {} of {} sets, {sessions} sessions",
            m.name(),
            fmt_sets(sets(&volume, m)),
            fmt_sets(d.settings.target(m))
        );
    }
}

/// The latest body measurements, oldest first, when there are any. Without
/// the weigh-ins when losing weight is not advised: they would give a pace.
pub(crate) fn body(out: &mut String, d: &AppData, now_ms: i64, date: &dyn Fn(i64) -> String) {
    let units = d.settings.units;
    let hide = d.settings.aim() == Aim::LoseWeight && not_advised(d, now_ms).is_some();
    let body: Vec<String> = Measure::ALL
        .iter()
        .filter(|&&m| !(hide && m == Measure::Bodyweight))
        .filter_map(|&m| {
            let entries = series(&d.body, m);
            let recent = &entries[entries.len().saturating_sub(BODY_ENTRIES)..];
            (!recent.is_empty()).then(|| {
                let values: Vec<String> = recent
                    .iter()
                    .map(|e| {
                        let value = fmt_kg(m.from_stored(e.value, units));
                        format!("{value} {} ({})", m.unit(units), date(e.at_ms))
                    })
                    .collect();
                format!("- {}: {}", m.name(), values.join(", "))
            })
        })
        .collect();
    if !body.is_empty() {
        let _ = writeln!(out, "\n## Body, oldest first\n{}", body.join("\n"));
    }
}

/// The athlete's data for the coach. `week` is this local week, and `date`
/// formats a timestamp in local time.
pub fn context(d: &AppData, now_ms: i64, week: Week, date: &dyn Fn(i64) -> String) -> String {
    let athlete = d.athlete(now_ms);
    let units = athlete.units;
    let mut out = String::new();
    header(&mut out, d, now_ms, week, date);
    let mut notes = d.coach.live_notes().peekable();
    if notes.peek().is_some() {
        out.push_str("\n## Coach notes from earlier chats (lasting facts, date last updated)\n");
        for n in notes {
            let _ = writeln!(out, "- {} ({})", n.text, date(n.updated_ms));
        }
    }
    let _ = writeln!(out, "\n## Rules the app follows\n{}", rules(units));

    match &d.plan {
        None => out.push_str("\n## Plan\nNo plan made yet.\n"),
        Some(plan) => {
            out.push_str("\n## Plan (next target for each exercise in brackets)\n");
            for (i, session) in plan.sessions.iter().enumerate() {
                let next = if i == d.next_session {
                    " (next up)"
                } else {
                    ""
                };
                session_lines(&mut out, session, d, &athlete, now_ms, next);
            }
            for w in &plan.warnings {
                let _ = writeln!(out, "Plan warning: {w}");
            }
            this_week(&mut out, d, &athlete, now_ms, week, date);
            swap_options(&mut out, d);
        }
    }

    last_7_days(&mut out, d, now_ms);

    body(&mut out, d, now_ms, date);

    let _ = writeln!(
        out,
        "\n## Recent workouts, newest first ({} logged in total)",
        d.logs.len()
    );
    if d.logs.is_empty() {
        out.push_str("No workouts logged yet.\n");
    }
    for w in d.logs.iter().rev().take(RECENT) {
        workout_lines(&mut out, w, units, date);
    }

    let unit = units.weight();
    let trends = logged_exercise_ids(&d.logs)
        .into_iter()
        .filter_map(|id| {
            let history = exercise_history(&d.logs, &id);
            let maxes: Vec<f32> = history
                .iter()
                .map(|h| h.e1rm)
                .filter(|v| *v > 0.0)
                .collect();
            let (first, last) = (maxes.first()?, maxes.last()?);
            Some(format!(
                "- {}: {} {unit} to {} {unit} over {} workouts",
                name(&id),
                units.fmt_whole(*first),
                units.fmt_whole(*last),
                maxes.len()
            ))
        })
        .collect::<Vec<_>>();
    if !trends.is_empty() {
        let _ = writeln!(
            out,
            "\n## Estimated max, first to latest\n{}",
            trends.join("\n")
        );
    }

    if let Some(active) = &d.active {
        out.push_str("\n## Workout in progress\n");
        workout_lines(&mut out, active, units, date);
    }

    if out.len() > MAX_CHARS {
        let mut cut = MAX_CHARS;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push_str("\n[cut for length]");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::{ExerciseLog, SetLog};
    use crate::program::{Settings, generate};

    fn date(ms: i64) -> String {
        format!("day {}", ms / DAY_MS)
    }

    /// Week `number`, begun at the start of time: every workout is this week's.
    fn week(number: i64) -> Week {
        Week {
            number,
            start_ms: 0,
        }
    }

    fn bench(started_ms: i64, kg: f32, reps: u8) -> WorkoutLog {
        WorkoutLog {
            started_ms,
            session_index: 0,
            session_name: "Upper A".into(),
            exercises: vec![ExerciseLog {
                planned: PlannedExercise {
                    exercise_id: "bench-press".into(),
                    sets: 3,
                    rep_min: 6,
                    rep_max: 10,
                    rir_min: 1,
                    rir_max: 3,
                    rest_s: 120,
                },
                sets: vec![
                    SetLog {
                        weight_kg: kg,
                        reps,
                        rir: Some(2),
                        done: true,
                        ..SetLog::default()
                    };
                    2
                ],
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

    /// Only after a break or on a climb, and only an offer: a rule that read
    /// as every session flagged good drafts d05 and d19 (eval, 20 Dec 2026).
    #[test]
    fn the_rules_give_the_open_set_and_its_offer() {
        assert!(
            RULES.contains("After a break or on a climb, set 1 is open, to about 2 reps left"),
            "{RULES}"
        );
        assert!(
            RULES.contains("the app offers the rest about 5% lighter or heavier"),
            "{RULES}"
        );
    }

    /// Without the rate the model guesses it: "about 10% lighter" (eval, 20 Dec 2026).
    #[test]
    fn the_rules_give_the_comeback_cut() {
        assert!(
            RULES.contains(
                "past 4 weeks, 1.5% lighter a week past the third (2.25% from 65), at most 35%"
            ),
            "{RULES}"
        );
    }
    #[test]
    fn empty_data_says_so() {
        let text = context(&AppData::default(), 10 * DAY_MS, week(0), &date);
        assert!(text.starts_with("Today: day 10\n"));
        assert!(
            text.contains(
                "goal build muscle; 4 days a week; 60 minute sessions; target 10 hard sets"
            )
        );
        assert!(text.contains("No plan made yet."));
        assert!(text.contains("No workouts logged yet."));
        assert!(text.contains(RULES));
    }

    #[test]
    fn a_chosen_split_is_named_and_auto_adds_nothing() {
        let auto = context(&AppData::default(), 10 * DAY_MS, week(0), &date);
        assert!(!auto.contains("Split:"));
        let mut d = AppData::default();
        d.settings.split = Split::PushPullLegs;
        let text = context(&d, 10 * DAY_MS, week(0), &date);
        assert!(text.contains("Split: Push/pull/legs.\n"), "{text}");
    }

    #[test]
    fn plan_targets_week_and_history_are_all_there() {
        let mut d = AppData {
            plan: Some(generate(&Settings::default())),
            ..AppData::default()
        };
        let now = 100 * DAY_MS;
        d.logs = vec![
            bench(now - 20 * DAY_MS, 60.0, 8),
            bench(now - 2 * DAY_MS, 62.5, 8),
        ];
        // The week began today: the two workouts are history, not this week's.
        let today = Week {
            number: 0,
            start_ms: now,
        };
        let text = context(&d, now, today, &date);
        assert!(text.contains("Upper A (next up):"));
        assert!(text.contains("- Bench Press: 3 sets of 6 to 10 reps, 1 to 3 in reserve, rest 2:00 [Target: 62.5 kg × 9, one more rep than last time.]"));
        assert!(text.contains("1 workouts. Hard sets against the weekly target"));
        assert!(text.contains("- Chest: 2 of 10 sets, 1 sessions"));
        assert!(text.contains("- Triceps: 1 of 10 sets, 1 sessions"));
        assert!(text.contains("- Back: 0 of 10 sets, 0 sessions"));
        assert!(text.contains("day 98, Upper A:\n- Bench Press: 62.5 kg x 8 (2 in reserve), 62.5 kg x 8 (2 in reserve)"));
        assert!(text.contains("- Bench Press: 80 kg to 83 kg over 2 workouts"));
        // Newest first.
        assert!(text.find("day 98").unwrap() < text.find("day 80").unwrap());
    }

    #[test]
    fn a_workout_in_progress_is_included() {
        let d = AppData {
            active: Some(bench(5 * DAY_MS, 70.0, 6)),
            ..AppData::default()
        };
        let text = context(&d, 5 * DAY_MS, week(0), &date);
        assert!(text.contains("## Workout in progress\nday 5, Upper A:\n- Bench Press: 70 kg x 6"));
    }

    #[test]
    fn coach_notes_are_listed_and_forgotten_ones_left_out() {
        let mut d = AppData::default();
        d.coach.apply_notes(
            &[
                "Left knee sore on deep squats".into(),
                "Trains before work".into(),
            ],
            3 * DAY_MS,
            &mut {
                let mut n = 0;
                move || {
                    n += 1;
                    n.to_string()
                }
            },
        );
        d.coach.forget_note("2", 4 * DAY_MS);
        let text = context(&d, 5 * DAY_MS, week(0), &date);
        assert!(text.contains("## Coach notes from earlier chats (lasting facts, date last updated)\n- Left knee sore on deep squats (day 3)\n"));
        assert!(!text.contains("Trains before work"));
        assert!(!context(&AppData::default(), 0, week(0), &date).contains("Coach notes"));
    }

    #[test]
    fn set_kinds_readiness_and_notes_reach_the_coach() {
        let mut w = bench(DAY_MS, 60.0, 8);
        w.exercises[0].sets[0].kind = SetKind::Warmup;
        w.exercises[0].sets[1].kind = SetKind::Failure;
        w.exercises[0].sets[1].rir = None;
        w.exercises[0].note = "Left shoulder pinched".into();
        w.readiness = Some(crate::log::Readiness {
            sleep: Feel::Poor,
            energy: Feel::Poor,
            soreness: Feel::Good,
        });
        let d = AppData {
            logs: vec![w],
            ..AppData::default()
        };
        let text = context(&d, 2 * DAY_MS, week(0), &date);
        assert!(text.contains("Before: sleep poor, energy poor, freshness good (rough day: one set fewer per exercise)\n"));
        // Warm-ups count for nothing, and ramp sets put some before every
        // first barbell lift, so the coach doesn't see them.
        assert!(text.contains(
            "- Bench Press: 60 kg x 8 (to failure)\n  Athlete's note: Left shoulder pinched\n"
        ));
    }

    #[test]
    fn block_focus_joints_deloads_and_body_reach_the_coach() {
        use crate::body::{BodyEntry, Measure};
        use crate::catalog::Joint;
        let mut settings = Settings {
            focus: vec![Muscle::Chest],
            spare: vec![Joint::Knees],
            ..Settings::default()
        };
        settings.block_weeks = 5;
        let mut plan = generate(&settings);
        plan.start_week = 100;
        let mut w = bench(DAY_MS, 60.0, 8);
        w.deload = true;
        let weigh = |id: &str, day: i64, value: f32| BodyEntry {
            id: id.into(),
            at_ms: day * DAY_MS,
            measure: Measure::Bodyweight,
            value,
            deleted: false,
        };
        let d = AppData {
            settings,
            plan: Some(plan),
            logs: vec![w],
            body: vec![weigh("b", 2, 80.5), weigh("a", 1, 81.0)],
            ..AppData::default()
        };
        let text = context(&d, 2 * DAY_MS, week(102), &date);
        assert!(text.contains("Focus muscles (higher target): Chest.\n"));
        assert!(text.contains("Joints to spare: Knees.\n"));
        assert!(text.contains("Training block: week 3 of 5; week 5 is the deload.\n"));
        assert!(text.contains("- Chest: 2 of 14 sets"));
        assert!(text.contains("day 1, Upper A (deload week):"));
        assert!(
            text.contains("## Body, oldest first\n- Bodyweight: 81 kg (day 1), 80.5 kg (day 2)\n")
        );
        let deload = context(&d, 2 * DAY_MS, week(104), &date);
        assert!(
            deload.contains(
                "Training block: week 5 of 5, the deload week. Deload week: half the sets"
            )
        );
    }

    #[test]
    fn a_goal_with_a_card_reaches_the_coach() {
        use crate::body::{BodyEntry, Measure};
        let mut d = crate::testkit::athlete(2, 1);
        let now = crate::testkit::NOW;
        let read = |d: &AppData| context(d, now, crate::testkit::week(), &crate::testkit::date);
        let before = read(&d);
        assert!(before.contains("Settings: goal build muscle;"));
        assert!(!before.contains("Goal so far"));

        for (i, (ago, kg)) in [(14, 80.0), (0, 79.0)].into_iter().enumerate() {
            d.add_body(BodyEntry {
                id: i.to_string(),
                at_ms: now - ago * DAY_MS,
                measure: Measure::Bodyweight,
                value: kg,
                deleted: false,
            });
        }
        // Weigh-ins alone change nothing for the goals without a card.
        let plain = read(&d);
        d.settings.set_aim(Aim::LoseWeight);
        let text = read(&d);
        assert!(text.contains("Settings: goal lose weight;"), "{text}");
        let line = text.lines().find(|l| l.starts_with("Goal so far")).unwrap();
        assert!(
            line.starts_with(
                "Goal so far: 79 kg, on 9 Dec 2026. 0.5 kg a week down. Steady. Lifts: "
            ),
            "{line}"
        );
        assert!(line.contains("trains exactly like build muscle"), "{line}");
        assert!(
            line.contains("both groups kept their lean mass: the one losing about 0.7% of bodyweight a week gained some, and the one losing about 1% gained none (Garthe et al. 2011)"),
            "{line}"
        );
        assert!(
            line.contains("no target weight or rate has been set"),
            "{line}"
        );
        assert!(line.contains("no calorie numbers"), "{line}");
        // That line and the goal's name are all that is added.
        let same = text
            .replace(&format!("{line}\n"), "")
            .replace("goal lose weight", "goal build muscle");
        assert_eq!(same, plain);

        d.settings.height_cm = Some(210.0);
        let text = read(&d);
        let line = text.lines().find(|l| l.starts_with("Goal so far")).unwrap();
        assert!(
            line.contains("Your weight is already low for your height."),
            "{line}"
        );
        assert!(
            line.contains("no pace, target or advice on losing weight"),
            "{line}"
        );
        assert!(!line.contains("Garthe") && !text.contains("210"), "{text}");
        // Nor the weigh-ins a pace could be worked out from.
        assert!(!text.contains("- Bodyweight:"), "{text}");
        d.settings.set_aim(Aim::BuildMuscle);
        assert!(read(&d).contains("- Bodyweight: 80 kg"));

        d.settings.set_aim(Aim::ToneUp);
        let text = read(&d);
        assert!(text.contains("Settings: goal tone up;"));
        let line = text.lines().find(|l| l.starts_with("Goal so far")).unwrap();
        assert!(
            line.contains("build similar muscle when sets go to failure (Lopez et al. 2021)"),
            "{line}"
        );
    }

    #[test]
    fn the_week_so_far_a_changed_week_and_swap_options_reach_the_coach() {
        use crate::change::{Change, Tweak};
        let settings = Settings::default();
        let mut d = AppData {
            plan: Some(generate(&settings)),
            settings,
            ..AppData::default()
        };
        let this = Week {
            number: 3,
            start_ms: 20 * DAY_MS,
        };
        d.logs = vec![bench(15 * DAY_MS, 60.0, 8), bench(21 * DAY_MS, 60.0, 8)];
        d.next_session = 1;
        let text = context(&d, 22 * DAY_MS, this, &date);
        assert!(text.contains("## This week (since Monday)\nDone: Upper A (day 21).\nLeft in the usual plan: Lower A, Upper B, Lower B.\n"));
        assert!(text.contains("\n## Swap options (same movement, suit the equipment and spared joints)\n- Bench Press: "));
        assert!(text.contains("Leg Press"));

        let two = Change::Week(Tweak {
            days: Some(2),
            ..Tweak::default()
        });
        d.apply_change(&two, this).unwrap();
        let text = context(&d, 22 * DAY_MS, this, &date);
        assert!(text.contains("Changed for the rest of this week only; the usual plan comes back next week. Sessions left:\nFull Body A:\n- "));
        assert!(text.contains("Full Body B:\n- "));
    }

    #[test]
    fn years_of_history_stay_within_the_limit() {
        let d = AppData {
            plan: Some(generate(&Settings::default())),
            logs: (0..500)
                .map(|i| bench(i * DAY_MS, 40.0 + i as f32 * 0.1, 8))
                .collect(),
            ..AppData::default()
        };
        let text = context(&d, 500 * DAY_MS, week(0), &date);
        assert!(text.len() <= MAX_CHARS + 20);
        // Only the latest workouts are spelled out.
        assert_eq!(text.matches(", Upper A:").count(), RECENT);
    }

    #[test]
    fn the_rules_name_the_pound_step() {
        let lb = rules(Units::Imperial);
        assert!(lb.contains("(5 lb)") && !lb.contains("kg"), "{lb}");
        assert_eq!(rules(Units::Metric), RULES);
    }
}
