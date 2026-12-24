//! What the training log says is worth asking the coach about: pain noted on
//! an exercise, a break, more sessions than days left, rough days in a row,
//! a stalled lift. Plain rules, so they cost nothing and can't be made up;
//! each comes with the question that asks the coach.

use crate::coach::name;
use crate::data::{AppData, Week};
use crate::log::WorkoutLog;
use crate::memory::Speaker;
use crate::trends::trends;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// The most shown at once.
const SHOWN: usize = 2;
/// A question already asked isn't suggested again for a week.
const ASKED_MS: i64 = 7 * DAY_MS;
/// How long a note about pain, and two rough days, stay worth asking about.
const RECENT_MS: i64 = 14 * DAY_MS;
/// Days off that make a break, as in the progression rules.
const BREAK_DAYS: i64 = 14;

const PAIN: [&str; 17] = [
    "pain", "pains", "painful", "hurt", "hurts", "hurting", "sore", "pinch", "pinched", "pinching",
    "tweak", "tweaked", "ache", "aching", "strained", "twinge", "injured",
];
/// A note with one of these says it didn't hurt, or no longer does.
const FINE: [&str; 8] = [
    "no", "not", "without", "free", "didn't", "gone", "better", "fine",
];

/// Something the log shows, and the question about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub title: String,
    pub detail: String,
    pub question: String,
}

fn plural(n: i64, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn hurts(note: &str) -> bool {
    let lower = note.to_lowercase().replace('’', "'");
    let words: Vec<&str> = lower
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .collect();
    words.iter().any(|w| PAIN.contains(w)) && !words.iter().any(|w| FINE.contains(w))
}

/// Exercises whose latest workout has a note about pain, newest first.
fn pain(d: &AppData, now_ms: i64) -> Vec<Notice> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    let recent = |w: &&WorkoutLog| w.started_ms >= now_ms - RECENT_MS;
    for e in d
        .logs
        .iter()
        .rev()
        .take_while(recent)
        .flat_map(|w| &w.exercises)
    {
        let id = e.planned.exercise_id.as_str();
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let note = e.note.trim();
        if hurts(note) {
            out.push(Notice {
                title: format!("Your note on {}", name(id)),
                detail: format!("“{note}”"),
                question: format!(
                    "I noted \"{note}\" on {}. Should I change anything?",
                    name(id)
                ),
            });
        }
    }
    out
}

/// More sessions left than days to do them, today included until trained.
fn short_week(d: &AppData, now_ms: i64, week: Week) -> Option<Notice> {
    let today = (now_ms - week.start_ms).div_euclid(DAY_MS);
    let trained_today = d
        .logs
        .last()
        .is_some_and(|w| w.started_ms >= week.start_ms + today * DAY_MS);
    let days = 7 - today - i64::from(trained_today);
    let left = d.left_this_week(week).len() as i64;
    (days > 0 && left > days).then(|| Notice {
        title: "This week won't fit".into(),
        detail: format!(
            "{} left, {} to train",
            plural(left, "session"),
            plural(days, "day")
        ),
        question: format!(
            "I can only train {} more {} this week. What should I do?",
            days,
            if days == 1 { "day" } else { "days" }
        ),
    })
}

fn rough_days(d: &AppData, now_ms: i64, week: Week) -> Option<Notice> {
    let mut last = d.logs.iter().rev().take(2);
    let rough = |w: Option<&WorkoutLog>| {
        w.is_some_and(|w| {
            w.started_ms >= now_ms - RECENT_MS && w.readiness.is_some_and(|r| r.rough())
        })
    };
    let deload = d.block(week.number).is_some_and(|b| b.deload());
    (rough(last.next()) && rough(last.next()) && !deload).then(|| Notice {
        title: "Two rough days in a row".into(),
        detail: "Poor sleep, energy or soreness before both".into(),
        question: "I felt rough before my last two sessions. Should I deload this week?".into(),
    })
}

/// What is worth asking about now, the most pressing first. Nothing during a
/// workout, or before there is a plan and a workout.
pub fn notices(d: &AppData, now_ms: i64, week: Week) -> Vec<Notice> {
    let (Some(last), Some(_), None) = (d.logs.last(), &d.plan, &d.active) else {
        return Vec::new();
    };
    let mut out = pain(d, now_ms);
    let days_off = (now_ms - last.started_ms) / DAY_MS;
    if days_off >= BREAK_DAYS {
        let weeks = plural(days_off / 7, "week");
        out.push(Notice {
            title: "Welcome back".into(),
            detail: format!("{weeks} since your last workout"),
            question: format!("I haven't trained for {weeks}. How should I start back?"),
        });
    } else {
        out.extend(short_week(d, now_ms, week));
        out.extend(rough_days(d, now_ms, week));
        // The first in the plan's order, which puts the main lifts first.
        let stuck = trends(d, now_ms).into_iter().find(|t| t.stalled);
        out.extend(stuck.map(|t| {
            let lift = name(&t.exercise_id);
            Notice {
                title: format!("{lift} is stuck"),
                detail: format!("No new best in {} workouts", t.since_best),
                question: format!(
                    "My {lift} has had no new best in {} workouts. Why, and what should I do?",
                    t.since_best
                ),
            }
        }));
    }
    let asked = |q: &str| {
        d.coach
            .chat
            .iter()
            .any(|m| m.from == Speaker::Athlete && m.at_ms >= now_ms - ASKED_MS && m.text == q)
    };
    out.retain(|n| !asked(&n.question));
    out.truncate(SHOWN);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::{Feel, Readiness};
    use crate::memory::ChatMessage;
    use crate::testkit::{DAY, NOW, athlete, week};

    fn titles(d: &AppData, now_ms: i64) -> Vec<String> {
        notices(d, now_ms, week())
            .into_iter()
            .map(|n| n.title)
            .collect()
    }

    #[test]
    fn nothing_to_say_about_an_athlete_on_track_or_a_new_one() {
        assert_eq!(titles(&athlete(2, 1), NOW), [""; 0]);
        assert_eq!(titles(&AppData::default(), NOW), [""; 0]);
        // A plan made on a Saturday, before any workout.
        assert_eq!(titles(&athlete(0, 0), NOW + 3 * DAY), [""; 0]);
    }

    #[test]
    fn a_note_about_pain_comes_up_until_that_exercise_goes_well() {
        let mut d = athlete(2, 1);
        let last = d.logs.len() - 1;
        d.logs[last].exercises[0].note = "Left shoulder pinched".into();
        let n = &notices(&d, NOW, week())[0];
        assert_eq!(n.title, "Your note on Bench Press");
        assert_eq!(n.detail, "“Left shoulder pinched”");
        assert_eq!(
            n.question,
            "I noted \"Left shoulder pinched\" on Bench Press. Should I change anything?"
        );
        // An older note, with a workout of that exercise since.
        let mut d = athlete(2, 1);
        let before = d.logs.len() - 5;
        assert_eq!(d.logs[before].session_name, "Upper A");
        d.logs[before].exercises[0].note = "Shoulder hurts".into();
        assert_eq!(titles(&d, NOW), [""; 0]);
    }

    #[test]
    fn a_note_that_says_it_is_fine_or_something_else_is_not_pain() {
        for note in [
            "No pain today",
            "shoulder didn’t hurt",
            "pain-free",
            "Knee pain gone",
            "Painted grip, seat 4",
            "",
        ] {
            assert!(!hurts(note), "{note}");
        }
        for note in ["Sharp pain, left knee", "elbow ACHE", "tweaked my back"] {
            assert!(hurts(note), "{note}");
        }
    }

    #[test]
    fn more_sessions_than_days_left_comes_up_with_the_days_left() {
        // One done on Monday, three left.
        let d = athlete(1, 1);
        assert_eq!(titles(&d, NOW + 2 * DAY), [""; 0], "Friday: three days");
        let n = &notices(&d, NOW + 3 * DAY, week())[0];
        assert_eq!(n.title, "This week won't fit");
        assert_eq!(n.detail, "3 sessions left, 2 days to train");
        assert_eq!(
            n.question,
            "I can only train 2 more days this week. What should I do?"
        );
        let n = &notices(&d, NOW + 4 * DAY, week())[0];
        assert_eq!(n.detail, "3 sessions left, 1 day to train");
        // Trained on Sunday: no day is left, so nothing can be done.
        let mut d = d;
        crate::testkit::train(&mut d, NOW + 4 * DAY - 7_200_000);
        assert_eq!(titles(&d, NOW + 4 * DAY), [""; 0]);
    }

    #[test]
    fn a_break_comes_up_alone_among_the_training_ones() {
        let d = athlete(4, 0);
        let now = NOW + 14 * DAY;
        let w = Week {
            number: week().number + 2,
            start_ms: week().start_ms + 14 * DAY,
        };
        let list = notices(&d, now, w);
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(list[0].detail, "2 weeks since your last workout");
        assert_eq!(
            list[0].question,
            "I haven't trained for 2 weeks. How should I start back?"
        );
    }

    #[test]
    fn two_rough_days_come_up_but_not_in_a_deload_week() {
        let mut d = athlete(1, 2);
        let n = d.logs.len();
        for w in &mut d.logs[n - 2..] {
            w.readiness = Some(Readiness {
                sleep: Feel::Poor,
                energy: Feel::Poor,
                soreness: Feel::Okay,
            });
        }
        assert_eq!(titles(&d, NOW), ["Two rough days in a row"]);
        d.deload_now(week().number);
        assert_eq!(titles(&d, NOW), [""; 0]);
    }

    #[test]
    fn a_stuck_lift_comes_up_the_main_one_until_it_is_asked_about() {
        let mut d = athlete(4, 1);
        let n = notices(&d, NOW, week());
        assert_eq!(n.len(), 1, "one lift at a time");
        assert_eq!(n[0].title, "Bench Press is stuck");
        assert_eq!(n[0].detail, "No new best in 3 workouts");
        d.coach.add_message(ChatMessage {
            id: "q".into(),
            at_ms: NOW - DAY,
            from: Speaker::Athlete,
            text: n[0].question.clone(),
        });
        assert_eq!(titles(&d, NOW), [""; 0]);
    }

    #[test]
    fn at_most_two_come_up_pain_first_and_none_during_a_workout() {
        let mut d = athlete(4, 1);
        let last = d.logs.len() - 1;
        d.logs[last].exercises[1].note = "elbow hurts".into();
        let now = NOW + 3 * DAY;
        let list = titles(&d, now);
        assert_eq!(list.len(), 2, "{list:?}");
        assert!(list[0].starts_with("Your note on "), "{list:?}");
        assert_eq!(list[1], "This week won't fit");
        d.start_workout(0, now, week().number, None);
        assert_eq!(titles(&d, now), [""; 0]);
    }
}
