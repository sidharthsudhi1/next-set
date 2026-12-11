//! A proposed change, shaped for the athlete to review: what differs between
//! the sessions before and after, and the headline the Coach tab's Tag shows.

use crate::catalog::{Equipment, Joint, Muscle, exercise};
use crate::change::{Change, Preview, Tweak};
use crate::program::{Goal, Session, Settings};

/// What differs between the sessions before and after a change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diff {
    pub sessions_before: usize,
    pub sessions_after: usize,
    /// Names of sessions only before, then only after, in session order.
    pub sessions_out: Vec<String>,
    pub sessions_in: Vec<String>,
    /// Exercise ids only before, then only after, in order of first use.
    pub exercises_out: Vec<String>,
    pub exercises_in: Vec<String>,
    /// Hard sets across all the sessions.
    pub sets_before: u32,
    pub sets_after: u32,
}

pub fn diff(before: &[Session], after: &[Session]) -> Diff {
    let names = |s: &[Session]| unique(s.iter().map(|x| &x.name));
    let ids = |s: &[Session]| unique(s.iter().flat_map(|x| &x.exercises).map(|e| &e.exercise_id));
    let sets = |s: &[Session]| {
        s.iter()
            .flat_map(|x| &x.exercises)
            .map(|e| u32::from(e.sets))
            .sum()
    };
    let only = |a: &[String], b: &[String]| -> Vec<String> {
        a.iter().filter(|x| !b.contains(x)).cloned().collect()
    };
    let (names_before, names_after) = (names(before), names(after));
    let (ids_before, ids_after) = (ids(before), ids(after));
    Diff {
        sessions_before: before.len(),
        sessions_after: after.len(),
        sessions_out: only(&names_before, &names_after),
        sessions_in: only(&names_after, &names_before),
        exercises_out: only(&ids_before, &ids_after),
        exercises_in: only(&ids_after, &ids_before),
        sets_before: sets(before),
        sets_after: sets(after),
    }
}

/// Each item once, in order of first appearance.
fn unique<'a>(items: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for i in items {
        if !out.contains(i) {
            out.push(i.clone());
        }
    }
    out
}

/// The Tag's big line: a number that moves, or the change in words.
#[derive(Clone, Debug, PartialEq)]
pub enum Headline {
    Moves {
        before: String,
        after: String,
        unit: &'static str,
    },
    Words(String),
}

/// The first that applies: a swap's new exercise; a new block's first week;
/// the number of sessions; the session length; other settings in words; the
/// hard sets; otherwise the change's title.
pub fn headline(change: &Change, p: &Preview, settings: &Settings) -> Headline {
    let d = diff(&p.before, &p.after);
    let moves = |before: u32, after: u32, unit| Headline::Moves {
        before: before.to_string(),
        after: after.to_string(),
        unit,
    };
    match change {
        Change::Swap { from, .. } => {
            // The exercise now in the swapped one's place; it may already be
            // elsewhere in the plan, so the diff can't tell.
            let at = p.before.iter().zip(&p.after).find_map(|(b, a)| {
                let i = b.exercises.iter().position(|e| e.exercise_id == *from)?;
                a.exercises.get(i)
            });
            let name = at.and_then(|e| exercise(&e.exercise_id));
            return Headline::Words(name.map_or(change.title(), |e| e.name).into());
        }
        Change::NewBlock => return Headline::Words("Week 1".into()),
        _ => {}
    }
    if d.sessions_before != d.sessions_after {
        let unit = if d.sessions_after == 1 {
            "session"
        } else {
            "sessions"
        };
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        return moves(count(d.sessions_before), count(d.sessions_after), unit);
    }
    if let Change::Week(t) | Change::Plan(t) = change {
        if let Some(m) = t.minutes.filter(|&m| m != settings.session_minutes) {
            return moves(settings.session_minutes.into(), m.into(), "min");
        }
        if let Some(words) = in_words(t, settings) {
            return Headline::Words(words);
        }
    }
    if d.sets_before != d.sets_after {
        return moves(d.sets_before, d.sets_after, "sets");
    }
    Headline::Words(change.title().into())
}

/// The first setting the tweak changes, other than days and minutes, as a
/// short phrase.
fn in_words(t: &Tweak, s: &Settings) -> Option<String> {
    fn same<T: PartialEq>(a: &[T], b: &[T]) -> bool {
        a.len() == b.len() && a.iter().all(|x| b.contains(x))
    }
    fn join<T: Copy>(items: &[T], name: fn(T) -> &'static str, sep: &str) -> String {
        items.iter().map(|&i| name(i)).collect::<Vec<_>>().join(sep)
    }
    if let Some(e) = t.equipment.as_ref().filter(|e| !same(e, &s.equipment)) {
        return Some(if e.is_empty() {
            "No equipment".into()
        } else {
            join(e, Equipment::name, " + ")
        });
    }
    if let Some(g) = t.goal.filter(|&g| g != s.goal) {
        return Some(
            match g {
                Goal::Hypertrophy => "Build muscle",
                Goal::Strength => "Get stronger",
            }
            .into(),
        );
    }
    if let Some(f) = t.focus.as_ref().filter(|f| !same(f, &s.focus)) {
        return Some(if f.is_empty() {
            "No focus muscles".into()
        } else {
            format!("Focus on {}", join(f, Muscle::name, " + "))
        });
    }
    if let Some(j) = t.spare.as_ref().filter(|j| !same(j, &s.spare)) {
        return Some(if j.is_empty() {
            "No joints spared".into()
        } else {
            format!("Spare {}", join(j, Joint::name, ", ").to_lowercase())
        });
    }
    if let Some(n) = t.weekly_sets.filter(|&n| n != s.weekly_sets) {
        return Some(format!("{n} sets a muscle"));
    }
    if let Some(n) = t.block_weeks.filter(|&n| n != s.block_weeks) {
        return Some(format!("{n}-week blocks"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Equipment, Joint, Muscle};
    use crate::change::Tweak;
    use crate::data::AppData;
    use crate::program::{Goal, PlannedExercise};
    use crate::testkit::{athlete, week};

    fn session(name: &str, exercises: &[(&str, u8)]) -> Session {
        Session {
            name: name.into(),
            exercises: exercises
                .iter()
                .map(|&(id, sets)| PlannedExercise {
                    exercise_id: id.into(),
                    sets,
                    rep_min: 8,
                    rep_max: 12,
                    rir_min: 1,
                    rir_max: 3,
                    rest_s: 90,
                })
                .collect(),
        }
    }

    fn moves(before: impl ToString, after: impl ToString, unit: &'static str) -> Headline {
        Headline::Moves {
            before: before.to_string(),
            after: after.to_string(),
            unit,
        }
    }

    /// The athlete has done one session this week, so three are left.
    fn three_left() -> AppData {
        athlete(2, 1)
    }

    fn head(d: &AppData, change: Change) -> Headline {
        let p = d.preview(&change, week()).expect("previews");
        headline(&change, &p, &d.settings)
    }

    fn week_change(t: Tweak) -> Change {
        Change::Week(t)
    }

    #[test]
    fn the_diff_lists_sessions_and_exercises_that_come_and_go() {
        let before = [
            session("Upper A", &[("bench-press", 3), ("lat-pulldown", 2)]),
            session("Lower A", &[("back-squat", 4), ("lat-pulldown", 1)]),
        ];
        let after = [
            session("Upper A", &[("bench-press", 3), ("db-row", 2)]),
            session("Full Body", &[("back-squat", 2)]),
        ];
        assert_eq!(
            diff(&before, &after),
            Diff {
                sessions_before: 2,
                sessions_after: 2,
                sessions_out: vec!["Lower A".into()],
                sessions_in: vec!["Full Body".into()],
                exercises_out: vec!["lat-pulldown".into()],
                exercises_in: vec!["db-row".into()],
                sets_before: 10,
                sets_after: 7,
            }
        );
        assert_eq!(diff(&before, &before).sessions_out, Vec::<String>::new());
        assert_eq!(diff(&[], &[]), Diff::default());
    }

    #[test]
    fn a_deload_keeps_the_sessions_and_halves_the_sets() {
        let d = three_left();
        let p = d.preview(&Change::Deload, week()).unwrap();
        let x = diff(&p.before, &p.after);
        assert_eq!((x.sessions_before, x.sessions_after), (3, 3));
        assert!(x.sessions_in.is_empty() && x.sessions_out.is_empty());
        assert!(x.exercises_in.is_empty() && x.exercises_out.is_empty());
        assert!(x.sets_after < x.sets_before, "{x:?}");
        assert_eq!(
            head(&d, Change::Deload),
            moves(x.sets_before, x.sets_after, "sets")
        );
    }

    #[test]
    fn fewer_sessions_lead_even_with_other_equipment() {
        let d = three_left();
        let hotel = week_change(Tweak {
            days: Some(2),
            equipment: Some(vec![Equipment::Dumbbell, Equipment::Bench]),
            ..Tweak::default()
        });
        assert_eq!(head(&d, hotel), moves(3, 2, "sessions"));
        let one = week_change(Tweak {
            days: Some(1),
            ..Tweak::default()
        });
        assert_eq!(head(&d, one), moves(3, 1, "session"));
    }

    #[test]
    fn shorter_sessions_show_the_minutes() {
        let d = three_left();
        let short = week_change(Tweak {
            minutes: Some(45),
            ..Tweak::default()
        });
        assert_eq!(head(&d, short), moves(60, 45, "min"));
    }

    #[test]
    fn other_settings_are_said_in_words() {
        let d = three_left();
        let words = |t: Tweak| head(&d, week_change(t));
        assert_eq!(
            words(Tweak {
                equipment: Some(vec![Equipment::Dumbbell, Equipment::Bench]),
                ..Tweak::default()
            }),
            Headline::Words("Dumbbells + Bench".into())
        );
        assert_eq!(
            words(Tweak {
                spare: Some(vec![Joint::Knees, Joint::LowerBack]),
                ..Tweak::default()
            }),
            Headline::Words("Spare knees, lower back".into())
        );
        let plan = |t: Tweak| head(&d, Change::Plan(t));
        assert_eq!(
            plan(Tweak {
                goal: Some(Goal::Strength),
                ..Tweak::default()
            }),
            Headline::Words("Get stronger".into())
        );
        assert_eq!(
            plan(Tweak {
                focus: Some(vec![Muscle::Chest]),
                ..Tweak::default()
            }),
            Headline::Words("Focus on Chest".into())
        );
        // Asking for what is already set is no change: the title stands in.
        assert_eq!(
            plan(Tweak {
                days: Some(4),
                ..Tweak::default()
            }),
            Headline::Words("Change your plan".into())
        );
    }

    #[test]
    fn a_swap_shows_the_new_exercise_and_a_new_block_its_first_week() {
        let d = three_left();
        let swap = Change::Swap {
            from: "back-squat",
            to: Some("leg-press"),
        };
        assert_eq!(head(&d, swap), Headline::Words("Leg Press".into()));
        assert_eq!(head(&d, Change::NewBlock), Headline::Words("Week 1".into()));
    }
}
