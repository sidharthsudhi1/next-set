//! The athlete card: the data every agent call sees. It stays short (about
//! 6,200 characters for a typical athlete), since the tools give details on
//! request. Notes carry the short ids (n1, n2…) that the note tools take.

use super::Intent;
use crate::change::{proposed, visible};
use crate::coach::{body, header, last_7_days, name, rules, workout_lines};
use crate::data::{AppData, Week};
use crate::memory::{Decision, Speaker};
use crate::program::{PlannedExercise, fmt_rest};
use crate::progression::{Step, next_target};
use crate::standards::Athlete;
use crate::trends::{Trend, trends};
use std::fmt::Write;

/// Chat messages the coach sees before the athlete's new one.
pub const HISTORY: usize = 10;

/// "- Bench Press: 3×6–10, RIR 1–3, rest 2:00 [next: 62.5 kg × 8]". The
/// reason for the target comes from `exercise_history`.
pub(super) fn exercise_line(
    pe: &PlannedExercise,
    d: &AppData,
    athlete: &Athlete,
    now_ms: i64,
) -> String {
    let t = next_target(pe, &d.logs, athlete, now_ms);
    let weight = athlete.units.text(t.weight_kg);
    let next = match t.step {
        Step::Start => "first time".to_string(),
        Step::Estimate(_) => format!("first time, try {weight} × {}", t.reps),
        _ if t.weight_kg <= 0.0 => format!("{} reps", t.reps),
        _ => format!("{weight} × {}", t.reps),
    };
    format!(
        "- {}: {}×{}–{}, RIR {}–{}, rest {} [next: {next}]",
        name(&pe.exercise_id),
        pe.sets,
        pe.rep_min,
        pe.rep_max,
        pe.rir_min,
        pe.rir_max,
        fmt_rest(pe.rest_s)
    )
}

/// This week's sessions done and left, in one line.
pub(super) fn week_line(d: &AppData, week: Week, date: &dyn Fn(i64) -> String) -> String {
    let done: Vec<String> = d
        .logs
        .iter()
        .filter(|w| w.started_ms >= week.start_ms)
        .map(|w| format!("{} ({})", w.session_name, date(w.started_ms)))
        .collect();
    let left: Vec<String> = d.left_this_week(week).into_iter().map(|s| s.name).collect();
    let changed = if d.week_plan_now(week.number).is_some() {
        " (changed for this week only)"
    } else {
        ""
    };
    let or = |list: Vec<String>, none: &str| {
        if list.is_empty() {
            none.to_string()
        } else {
            list.join(", ")
        }
    };
    format!(
        "This week, since Monday{changed}: done {}; left {}.",
        or(done, "nothing yet"),
        or(left, "nothing")
    )
}

/// The last workout, and the time before of the same session, set by set.
fn last_two(out: &mut String, d: &AppData, date: &dyn Fn(i64) -> String) {
    let Some(last) = d.logs.last() else {
        out.push_str("\n## Last workout\nNo workouts logged yet.\n");
        return;
    };
    out.push_str("\n## Last workout\n");
    let units = d.settings.units;
    workout_lines(out, last, units, date);
    let before = d
        .logs
        .iter()
        .rev()
        .skip(1)
        .find(|w| w.session_name == last.session_name);
    if let Some(before) = before {
        out.push_str("\n## The time before, same session\n");
        workout_lines(out, before, units, date);
    }
}

/// Lifts named in each list on a check-in's card.
const LIFTS: usize = 6;

/// The planned lifts going up and the stuck ones, when there are any.
fn lifts(out: &mut String, d: &AppData, now_ms: i64) {
    let units = d.settings.units;
    let all = trends(d, now_ms);
    let (stuck, moving): (Vec<Trend>, Vec<Trend>) = all.into_iter().partition(|t| t.stalled);
    let up: Vec<String> = moving
        .iter()
        .filter(|t| units.from_kg(t.last).round() > units.from_kg(t.first).round())
        .take(LIFTS)
        .map(|t| {
            let (lift, unit) = (name(&t.exercise_id), units.weight());
            let (first, last) = (units.fmt_whole(t.first), units.fmt_whole(t.last));
            format!("{lift} ({first} {unit} → {last} {unit})")
        })
        .collect();
    let stuck: Vec<&str> = stuck
        .iter()
        .take(LIFTS)
        .map(|t| name(&t.exercise_id))
        .collect();
    if up.is_empty() && stuck.is_empty() {
        return;
    }
    out.push_str("\n## Lifts over the last 8 weeks (estimated max)\n");
    if !up.is_empty() {
        let _ = writeln!(out, "Up: {}.", up.join(", "));
    }
    if !stuck.is_empty() {
        let _ = writeln!(
            out,
            "No new best in 3 or more workouts and 2 weeks: {}.",
            stuck.join(", ")
        );
    }
}

/// The athlete card for one intent. `week` is this local week, and `date`
/// formats a timestamp in local time.
pub fn card(
    d: &AppData,
    intent: Intent,
    now_ms: i64,
    week: Week,
    date: &dyn Fn(i64) -> String,
) -> String {
    let athlete = d.athlete(now_ms);
    let mut out = String::new();
    header(&mut out, d, now_ms, week, date);
    let notes = d.coach.note_aliases();
    if !notes.is_empty() {
        out.push_str("\n## Notes from earlier chats (id, lasting fact, date last updated)\n");
        for (alias, n) in notes {
            let _ = writeln!(out, "- [{alias}] {} ({})", n.text, date(n.updated_ms));
        }
    }
    let _ = writeln!(out, "\n## Rules the app follows\n{}", rules(athlete.units));
    match &d.plan {
        None => out.push_str("\n## Plan\nNo plan made yet.\n"),
        Some(plan) => {
            out.push_str("\n## Plan (sets×reps, reps in reserve, rest, next target)\n");
            for (i, session) in plan.sessions.iter().enumerate() {
                let next = if i == d.next_session {
                    " (next up)"
                } else {
                    ""
                };
                let _ = writeln!(out, "{}{next}:", session.name);
                for pe in &session.exercises {
                    let _ = writeln!(out, "{}", exercise_line(pe, d, &athlete, now_ms));
                }
            }
            for w in &plan.warnings {
                let _ = writeln!(out, "Plan warning: {w}");
            }
            let _ = writeln!(out, "{}", week_line(d, week, date));
        }
    }
    match intent {
        Intent::Review => last_two(&mut out, d, date),
        Intent::Checkin => {
            last_7_days(&mut out, d, now_ms);
            lifts(&mut out, d, now_ms);
            body(&mut out, d, now_ms, date);
        }
        Intent::Ask | Intent::Change | Intent::Chat => {}
    }
    if let Some(active) = &d.active {
        out.push_str("\n## Workout in progress\n");
        workout_lines(&mut out, active, athlete.units, date);
    }
    out
}

/// The last `HISTORY` chat messages, oldest first. A coach message's change
/// becomes words, such as "[Proposed: this week: 2 more sessions. Applied:
/// no]", made from the change alone, since a fresh preview could fail on
/// today's data.
pub fn history(d: &AppData) -> Vec<(Speaker, String)> {
    let chat = &d.coach.chat;
    chat[chat.len().saturating_sub(HISTORY)..]
        .iter()
        .map(|m| {
            let text = match (m.from, proposed(&m.text)) {
                (Speaker::Coach, Some(change)) => {
                    let said = match change {
                        Ok(c) => format!(
                            "[Proposed: {}. Applied: {}]",
                            c.describe(),
                            match d.coach.decision(&m.id) {
                                Decision::Waiting => "no",
                                Decision::Dismissed => "no, the athlete dismissed it",
                                Decision::Applied => "yes",
                                Decision::Undone => "yes, then the athlete undid it",
                            }
                        ),
                        Err(_) => "[Proposed a change the app couldn't read]".to_string(),
                    };
                    let shown = visible(&m.text);
                    if shown.is_empty() {
                        said
                    } else {
                        format!("{shown}\n{said}")
                    }
                }
                _ => m.text.clone(),
            };
            (m.from, text)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{BodyEntry, Measure};
    use crate::change::{Change, Tweak};
    use crate::coach::RULES;
    use crate::memory::{ChatMessage, Note};
    use crate::testkit::{NOW, athlete, athlete_in, date, week};
    use crate::units::Units;

    fn card_for(d: &AppData, intent: Intent) -> String {
        card(d, intent, NOW, week(), &date)
    }

    fn with_note(mut d: AppData) -> AppData {
        d.coach.notes.push(Note {
            id: "k3x9".into(),
            text: "Left knee sore on squats".into(),
            updated_ms: NOW,
            deleted: false,
        });
        d
    }

    #[test]
    fn every_card_has_the_date_settings_notes_rules_plan_and_week() {
        let d = with_note(athlete(3, 1));
        for intent in Intent::ALL {
            let c = card_for(&d, intent);
            for part in [
                "Today: 9 Dec 2026\n",
                "Settings: goal build muscle; 4 days a week;",
                "Training block: week 4 of 6; week 6 is the deload.\n",
                "- [n1] Left knee sore on squats (9 Dec 2026)\n",
                RULES,
                "Lower A (next up):\n- Back Squat: 3×6–10, RIR 1–3, rest 2:00 [next: 70 kg × 9]\n",
                "- Pull-Up: 2×6–10, RIR 1–3, rest 2:00 [next: 9 reps]\n",
                "This week, since Monday: done Upper A (7 Dec 2026); left Lower A, Upper B, Lower B.\n",
            ] {
                assert!(c.contains(part), "{intent:?} card lacks {part:?}:\n{c}");
            }
        }
    }

    #[test]
    fn cards_leave_workouts_swaps_and_trends_to_the_tools() {
        let d = athlete(3, 1);
        for intent in [Intent::Ask, Intent::Change, Intent::Chat] {
            let c = card_for(&d, intent);
            for gone in [
                "## Last 7 days",
                "## Recent workouts",
                "## Swap options",
                "## Estimated max",
                "## Last workout",
                "kg x 8",
            ] {
                assert!(!c.contains(gone), "{intent:?} card has {gone:?}:\n{c}");
            }
        }
    }

    #[test]
    fn the_week_line_says_what_is_done_and_left_and_when_the_week_changed() {
        let c = card_for(&athlete(0, 0), Intent::Ask);
        assert!(
            c.contains("This week, since Monday: done nothing yet; left Upper A, Lower A, Upper B, Lower B.\n"),
            "{c}"
        );
        let mut d = athlete(3, 1);
        let two = Change::Week(Tweak {
            days: Some(2),
            ..Tweak::default()
        });
        d.apply_change(&two, week()).unwrap();
        let c = card_for(&d, Intent::Ask);
        assert!(
            c.contains("This week, since Monday (changed for this week only): done Upper A (7 Dec 2026); left Full Body A, Full Body B.\n"),
            "{c}"
        );
    }

    #[test]
    fn a_review_card_adds_the_last_workout_and_the_time_before_of_that_session() {
        let c = card_for(&athlete(3, 2), Intent::Review);
        let last = c
            .find("## Last workout\n8 Dec 2026, Lower A:\n- Back Squat: 70 kg x 8 (2 in reserve),")
            .unwrap_or_else(|| panic!("{c}"));
        let before = c
            .find("## The time before, same session\n1 Dec 2026, Lower A:\n- Back Squat:")
            .unwrap_or_else(|| panic!("{c}"));
        assert!(last < before);
        assert!(!c.contains("## Last 7 days"));
    }

    #[test]
    fn a_checkin_card_names_the_lifts_going_up_and_the_stuck_ones() {
        let mut d = athlete(4, 2);
        for s in &mut d.logs.last_mut().unwrap().exercises[0].sets {
            s.weight_kg += 5.0;
        }
        let c = card_for(&d, Intent::Checkin);
        assert!(
            c.contains(
                "\n## Lifts over the last 8 weeks (estimated max)\nUp: Back Squat (93 kg → 100 kg).\nNo new best in 3 or more workouts and 2 weeks: Bench Press, "
            ),
            "{c}"
        );
        assert!(!card_for(&d, Intent::Change).contains("## Lifts"));
        // With one workout of each lift there is nothing to compare.
        assert!(!card_for(&athlete(0, 1), Intent::Checkin).contains("## Lifts"));
    }

    #[test]
    fn a_checkin_leaves_out_weigh_ins_when_losing_weight_is_not_advised() {
        let mut d = athlete(3, 2);
        for (i, kg) in [60.0, 59.0].into_iter().enumerate() {
            d.body.push(BodyEntry {
                id: i.to_string(),
                at_ms: NOW - crate::testkit::DAY * (14 - 14 * i as i64),
                measure: Measure::Bodyweight,
                value: kg,
                deleted: false,
            });
        }
        d.settings.set_aim(crate::aim::Aim::LoseWeight);
        assert!(card_for(&d, Intent::Checkin).contains("- Bodyweight: 60 kg"));
        d.settings.born = Some(2011);
        let text = card_for(&d, Intent::Checkin);
        assert!(!text.contains("- Bodyweight"), "{text}");
    }

    #[test]
    fn a_checkin_card_adds_the_last_7_days_and_any_body_measurements() {
        let mut d = athlete(3, 1);
        let c = card_for(&d, Intent::Checkin);
        assert!(c.contains("## Last 7 days\n"), "{c}");
        assert!(!c.contains("## Body"));
        d.body.push(BodyEntry {
            id: "b1".into(),
            at_ms: NOW,
            measure: Measure::Bodyweight,
            value: 80.0,
            deleted: false,
        });
        let c = card_for(&d, Intent::Checkin);
        assert!(
            c.contains("## Body, oldest first\n- Bodyweight: 80 kg (9 Dec 2026)"),
            "{c}"
        );
        assert!(!card_for(&d, Intent::Ask).contains("## Body"));
    }

    #[test]
    fn a_workout_in_progress_is_shown() {
        let mut d = athlete(3, 1);
        d.start_workout(d.next_session, NOW, week().number, None);
        let c = card_for(&d, Intent::Ask);
        assert!(
            c.contains("## Workout in progress\n9 Dec 2026, Lower A:\n"),
            "{c}"
        );
    }

    /// 6,000 until the open set 1 joined the rules (Phase 3 of progression).
    #[test]
    fn the_default_athletes_card_fits_in_6200_characters() {
        let d = with_note(athlete(3, 1));
        for intent in Intent::ALL {
            let n = card_for(&d, intent).chars().count();
            assert!(n <= 6_200, "{intent:?}: {n} characters");
        }
    }

    #[test]
    fn history_keeps_the_last_10_messages_and_puts_proposals_in_words() {
        let mut d = athlete(3, 1);
        let mut say = |id: &str, from: Speaker, text: &str| {
            d.coach.add_message(ChatMessage {
                id: id.into(),
                at_ms: 0,
                from,
                text: text.into(),
            })
        };
        for i in 0..10 {
            say(&format!("a{i}"), Speaker::Athlete, &format!("q{i}"));
        }
        say(
            "c1",
            Speaker::Coach,
            "Two sessions it is.\n<change>{\"change\":\"week\",\"days\":2}</change>",
        );
        say(
            "c2",
            Speaker::Coach,
            "Try this.\n<change>{\"change\":\"swap\",\"from\":\"Back Squat\",\"to\":\"Leg Press\"}</change>",
        );
        say(
            "c3",
            Speaker::Coach,
            "Hmm.\n<change>{\"change\":\"week\",\"days\":9}</change>",
        );
        say("c4", Speaker::Coach, "<change>deload</change>");
        say("c5", Speaker::Coach, "<change>deload</change>");
        say("c6", Speaker::Coach, "<change>deload</change>");
        d.coach.mark_applied("c2");
        d.coach.mark_dismissed("c5");
        d.coach.mark_applied("c6");
        d.coach.mark_undone("c6");
        let h = history(&d);
        assert_eq!(h.len(), 10);
        assert_eq!(h[0], (Speaker::Athlete, "q6".to_string()));
        assert_eq!(
            h[4..],
            [
                (
                    Speaker::Coach,
                    "Two sessions it is.\n[Proposed: this week: 2 more sessions. Applied: no]"
                        .to_string()
                ),
                (
                    Speaker::Coach,
                    "Try this.\n[Proposed: swap Back Squat for Leg Press. Applied: yes]"
                        .to_string()
                ),
                (
                    Speaker::Coach,
                    "Hmm.\n[Proposed a change the app couldn't read]".to_string()
                ),
                (
                    Speaker::Coach,
                    "[Proposed: a deload this week. Applied: no]".to_string()
                ),
                (
                    Speaker::Coach,
                    "[Proposed: a deload this week. Applied: no, the athlete dismissed it]"
                        .to_string()
                ),
                (
                    Speaker::Coach,
                    "[Proposed: a deload this week. Applied: yes, then the athlete undid it]"
                        .to_string()
                ),
            ]
        );
    }

    #[test]
    fn a_first_guess_is_marked_as_one() {
        // The athlete benches but has never done dumbbell bench.
        let d = athlete(2, 0);
        let pe = PlannedExercise {
            exercise_id: "db-bench-press".into(),
            sets: 3,
            rep_min: 6,
            rep_max: 10,
            rir_min: 1,
            rir_max: 3,
            rest_s: 120,
        };
        let line = exercise_line(&pe, &d, &Athlete::default(), NOW);
        assert!(line.contains("[next: first time, try "), "{line}");
        assert!(line.ends_with(" kg × 10]"), "{line}");
    }

    /// Three weeks of training in pounds, with a weigh-in and a waist entry.
    fn in_pounds() -> AppData {
        let mut d = athlete_in(Units::Imperial, 3, 1);
        for (id, measure, typed) in [
            ("a", Measure::Bodyweight, 180.5),
            ("b", Measure::Waist, 33.5),
        ] {
            d.add_body(BodyEntry {
                id: id.into(),
                at_ms: NOW,
                measure,
                value: measure.to_stored(typed, Units::Imperial),
                deleted: false,
            });
        }
        d
    }

    #[test]
    fn the_card_is_all_pounds() {
        let d = in_pounds();
        let mut texts: Vec<String> = Intent::ALL.iter().map(|i| card_for(&d, *i)).collect();
        let checkin = &texts[Intent::ALL
            .iter()
            .position(|i| *i == Intent::Checkin)
            .unwrap()];
        assert!(checkin.contains("Bodyweight: 180.5 lb (9 Dec 2026)"));
        assert!(checkin.contains("Waist: 33.5 in (9 Dec 2026)"));
        texts.push(crate::coach::context(&d, NOW, week(), &date));
        for (tool, args) in [
            ("week_status", "{}"),
            ("exercise_history", r#"{"exercise":"Bench Press"}"#),
            ("progress", "{}"),
        ] {
            let mut tools = crate::agent::tools::Tools::new(&d);
            texts.push(tools.run(&d, tool, args, NOW, week(), &date).unwrap());
        }
        for t in texts {
            assert!(t.contains(" lb"), "{t}");
            assert!(!t.contains(" kg") && !t.contains(" cm"), "{t}");
        }
    }

    #[test]
    fn only_a_card_in_pounds_says_so() {
        let line = "Weights are in pounds.\n";
        assert!(card_for(&in_pounds(), Intent::Ask).contains(line));
        assert!(!card_for(&athlete(3, 1), Intent::Ask).contains(line));
    }
}
