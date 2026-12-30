//! The tools the coach calls during a turn, run on the phone. The Worker owns
//! their JSON schemas (worker/src/agent.js). Results are short plain text, and
//! an error says how to fix the call.

use super::card::{exercise_line, week_line};
use crate::change::{Change, Preview, find_exercise, parse, proposed};
use crate::coach::{block_line, muscle_lines, name, set_text};
use crate::data::{AppData, Week};
use crate::memory::{CoachMemory, Decision, MAX_NOTES, NOTE_CHARS, Note, NoteError, Speaker};
use crate::program::Session;
use crate::progression::next_target;
use crate::standards::Athlete;
use crate::trends;
use crate::volume::fmt_sets;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt::Write;

/// Every tool, as the Worker's schemas name them.
pub const NAMES: [&str; 7] = [
    "week_status",
    "exercise_history",
    "progress",
    "propose_change",
    "add_note",
    "update_note",
    "forget_note",
];
/// Tool calls a turn may make, failed ones included.
pub const MAX_CALLS: u8 = 6;
/// `propose_change` calls a turn may make.
pub const MAX_PROPOSALS: u8 = 3;

/// A change to the notes, made when the turn finishes, so a failed turn
/// changes nothing. Ids are `Note` ids, not the short ones.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum NoteOp {
    Add(String),
    Update { id: String, text: String },
    Forget(String),
}

/// The change the athlete will see, from the last `propose_change` that
/// worked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    /// As `Change::to_json` writes it.
    pub json: String,
    /// What `propose_change` returned.
    pub preview: String,
}

/// The tools' state through one turn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tools {
    calls: u8,
    proposals: u8,
    proposal: Option<Proposal>,
    /// The notes as the turn found them.
    before: Vec<Note>,
    /// The notes as the tools have left them.
    notes: CoachMemory,
    /// Short id and note id, fixed for the turn, so forgetting n1 doesn't
    /// make n2 the new n1. A new note gets the next short id.
    aliases: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct HistoryArgs {
    exercise: String,
    last: Option<i64>,
}

#[derive(Deserialize)]
struct TextArgs {
    text: String,
}

#[derive(Deserialize)]
struct IdArgs {
    id: String,
}

#[derive(Deserialize)]
struct RewriteArgs {
    id: String,
    text: String,
}

fn args<T: DeserializeOwned>(arguments: &str, like: &str) -> Result<T, String> {
    serde_json::from_str(arguments).map_err(|_| format!("Arguments must be JSON like {like}."))
}

/// Sessions done and left this week, with the exercises left, and the hard
/// sets so far per muscle.
fn week_status(
    d: &AppData,
    athlete: &Athlete,
    now_ms: i64,
    week: Week,
    date: &dyn Fn(i64) -> String,
) -> String {
    let mut out = String::new();
    if let Some(line) = block_line(d, week) {
        let _ = writeln!(out, "{line}");
    }
    let _ = writeln!(out, "{}", week_line(d, week, date));
    let left = d.left_this_week(week);
    if !left.is_empty() {
        out.push_str("\nSessions left:\n");
        for s in &left {
            let _ = writeln!(out, "{}:", s.name);
            for pe in &s.exercises {
                let _ = writeln!(out, "{}", exercise_line(pe, d, athlete, now_ms));
            }
        }
    }
    out.push_str("\nHard sets so far this week against the weekly target, and sessions (target 2), per muscle:\n");
    muscle_lines(&mut out, d, week.start_ms);
    out
}

/// The plan's exercises, each once, in plan order.
fn plan_exercises(d: &AppData) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for pe in d
        .plan
        .iter()
        .flat_map(|p| &p.sessions)
        .flat_map(|s| &s.exercises)
    {
        let n = name(&pe.exercise_id);
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

fn in_the_plan(d: &AppData) -> String {
    format!("In the plan: {}.", plan_exercises(d).join(", "))
}

fn exercise_history(
    d: &AppData,
    athlete: &Athlete,
    now_ms: i64,
    a: HistoryArgs,
    date: &dyn Fn(i64) -> String,
) -> Result<String, String> {
    let ex = find_exercise(&a.exercise)
        .map_err(|_| format!("Unknown exercise \"{}\". {}", a.exercise, in_the_plan(d)))?;
    let last = a.last.unwrap_or(5).clamp(1, 10) as usize;
    let workouts: Vec<String> = d
        .logs
        .iter()
        .rev()
        .filter_map(|w| {
            let sets: Vec<String> = w
                .exercises
                .iter()
                .filter(|e| e.planned.exercise_id == ex.id)
                .flat_map(|e| {
                    e.sets
                        .iter()
                        .filter(|s| s.done && s.counts())
                        .map(|s| set_text(s, athlete.units))
                })
                .collect();
            (!sets.is_empty()).then(|| {
                format!(
                    "- {}, {}: {}",
                    date(w.started_ms),
                    w.session_name,
                    sets.join(", ")
                )
            })
        })
        .take(last)
        .collect();
    let mut lines = if workouts.is_empty() {
        vec![format!("No workouts with {} logged yet.", ex.name)]
    } else {
        let mut l = vec![format!("{}, newest first:", ex.name)];
        l.extend(workouts);
        l
    };
    let planned: Vec<String> = d
        .plan
        .iter()
        .flat_map(|p| &p.sessions)
        .flat_map(|s| {
            s.exercises
                .iter()
                .filter(|pe| pe.exercise_id == ex.id)
                .map(|pe| {
                    format!(
                        "Next time in {}: {}",
                        s.name,
                        next_target(pe, &d.logs, athlete, now_ms).describe(pe, athlete.units)
                    )
                })
        })
        .collect();
    if planned.is_empty() {
        lines.push(format!(
            "{} isn't in the plan, so it has no next target.",
            ex.name
        ));
    }
    lines.extend(planned);
    Ok(lines.join("\n"))
}

/// Each planned lift's trend, then the weeks of work behind them. After 2
/// weeks off it starts with when the last workout was: the lines below are then
/// thin or empty, which reads as if nothing was ever logged.
fn progress(d: &AppData, now_ms: i64, week: Week, date: &dyn Fn(i64) -> String) -> String {
    let mut out = String::new();
    if let Some(w) = d.logs.last() {
        let weeks = (now_ms - w.started_ms) / (7 * 24 * 60 * 60 * 1000);
        if weeks >= 2 {
            let _ = writeln!(
                out,
                "The last workout was on {}, {weeks} weeks ago. exercise_history has a lift's workouts from before the break, its next target and why it changed.",
                date(w.started_ms)
            );
        }
    }
    out.push_str(
        "Estimated max over the last 8 weeks, first to latest workout, deload weeks left out:\n",
    );
    trends::lift_lines(&mut out, d, now_ms);
    out.push('\n');
    trends::week_lines(&mut out, d, week);
    out
}

fn session_list(out: &mut String, label: &str, sessions: &[Session]) {
    if sessions.is_empty() {
        let _ = writeln!(out, "{label}: no sessions.");
        return;
    }
    let _ = writeln!(out, "{label}:");
    for s in sessions {
        let sets: u32 = s.exercises.iter().map(|pe| u32::from(pe.sets)).sum();
        let names: Vec<&str> = s.exercises.iter().map(|pe| name(&pe.exercise_id)).collect();
        let _ = writeln!(
            out,
            "- {} ({} min, {sets} sets): {}",
            s.name,
            s.minutes(),
            names.join(", ")
        );
    }
}

/// What the athlete will see: the card's title and summary, Before and
/// After, and the weekly sets that change.
fn preview_text(d: &AppData, change: &Change, p: &Preview) -> String {
    let mut out = String::from(
        "Proposed. The athlete sees this with an Apply button, and nothing changes until they tap it.\n",
    );
    let _ = writeln!(out, "{}\n{}", p.title, p.summary);
    if let Change::Swap { from, .. } = change {
        // The exercise that took `from`'s place.
        let chosen = p
            .before
            .iter()
            .zip(&p.after)
            .flat_map(|(b, a)| b.exercises.iter().zip(&a.exercises))
            .find(|(b, _)| b.exercise_id == *from)
            .map(|(_, a)| a.exercise_id.as_str());
        let others: Vec<&str> = d
            .swap_options(from)
            .into_iter()
            .filter(|e| Some(e.id) != chosen)
            .map(|e| e.name)
            .collect();
        if !others.is_empty() {
            let _ = writeln!(
                out,
                "Other options for {}: {}.",
                name(from),
                others.join(", ")
            );
        }
    }
    session_list(&mut out, "Before", &p.before);
    session_list(&mut out, "After", &p.after);
    if !p.sets.is_empty() {
        out.push_str("Weekly hard sets that change:\n");
        for c in &p.sets {
            let _ = writeln!(
                out,
                "- {}: {} → {} (target {})",
                c.muscle.name(),
                fmt_sets(c.before),
                fmt_sets(c.after),
                fmt_sets(c.target)
            );
        }
    }
    out
}

impl Proposal {
    fn new(d: &AppData, change: &Change, p: &Preview) -> Proposal {
        Proposal {
            json: change.to_json(),
            preview: preview_text(d, change, p).trim_end().to_string(),
        }
    }
}

/// The newest change the coach proposed in the chat, while the athlete can
/// still apply it.
pub(super) fn waiting_proposal(d: &AppData, week: Week) -> Option<Proposal> {
    let (m, change) = d
        .coach
        .chat
        .iter()
        .rev()
        .filter(|m| m.from == Speaker::Coach)
        .find_map(|m| proposed(&m.text).map(|c| (m, c)))?;
    let change = change.ok()?;
    let lapsed = change.this_week_only() && m.at_ms < week.start_ms;
    if lapsed || d.coach.decision(&m.id) != Decision::Waiting {
        return None;
    }
    let p = d.preview(&change, week).ok().filter(|p| p.changes)?;
    Some(Proposal::new(d, &change, &p))
}

/// The arguments with `total` turned into `days`, when a week change gives
/// the week's total; None when there is no total.
fn week_total(d: &AppData, week: Week, raw: &Value) -> Option<Result<String, String>> {
    // Some models send unused fields as null.
    let given = |key| raw.get(key).filter(|v| !v.is_null());
    let total = given("total")?;
    let kind = raw.get("change").and_then(Value::as_str).unwrap_or("");
    if !kind.eq_ignore_ascii_case("week") {
        return Some(Err(format!(
            "total is for week changes; for {kind}, days is sessions a week"
        )));
    }
    if given("days").is_some() {
        return Some(Err("give days or total, not both".into()));
    }
    let Some(total) = total.as_u64() else {
        return Some(Err("total must be a whole number of sessions".into()));
    };
    let done = d.done_this_week(week) as u64;
    if total <= done {
        let sessions = if done == 1 {
            "1 session is".to_string()
        } else {
            format!("{done} sessions are")
        };
        return Some(Err(format!(
            "{sessions} done this week already, so a total of {total} leaves none to do"
        )));
    }
    let left = total - done;
    if left > 6 {
        return Some(Err(format!(
            "a total of {total} with {done} done leaves {left} to do, and the app plans 1 to 6"
        )));
    }
    let mut args = raw.clone();
    let map = args.as_object_mut()?;
    map.remove("total");
    map.insert("days".into(), Value::from(left));
    Some(Ok(args.to_string()))
}

/// Why a change that previews fine would change nothing, and what to set.
fn nothing_changes(change: &Change, p: &Preview) -> String {
    let why = match change {
        Change::Week(_) if p.before.is_empty() => "no sessions are left this week. To add some, set days to how many the athlete can still do".to_string(),
        Change::Week(_) => {
            let names: Vec<&str> = p.before.iter().map(|s| s.name.as_str()).collect();
            format!(
                "{} left this week ({}), and this keeps them. To have N sessions instead, set days to N",
                if names.len() == 1 {
                    "1 session is".to_string()
                } else {
                    format!("{} sessions are", names.len())
                },
                names.join(", ")
            )
        }
        Change::Plan(_) => "the plan already has these settings. Set only what should differ from the Settings line".into(),
        Change::Deload => "this week is already the deload week".into(),
        Change::NewBlock => "this block started this week".into(),
        Change::Swap { .. } => "the plan stays the same".into(),
    };
    format!("This changes nothing: {why}.")
}

/// For a swap that can't be made: the options for the exercise to replace,
/// or the plan's exercises when it isn't in the plan.
fn swap_hint(d: &AppData, args: &Value) -> String {
    let from = args
        .get("from")
        .and_then(Value::as_str)
        .and_then(|n| find_exercise(n).ok())
        .filter(|e| plan_exercises(d).contains(&e.name));
    match from {
        None => format!(" {}", in_the_plan(d)),
        Some(e) => {
            let options: Vec<&str> = d.swap_options(e.id).into_iter().map(|o| o.name).collect();
            if options.is_empty() {
                String::new()
            } else {
                format!(" Options for {}: {}.", e.name, options.join(", "))
            }
        }
    }
}

impl Tools {
    pub fn new(d: &AppData) -> Tools {
        Tools {
            calls: 0,
            proposals: 0,
            proposal: None,
            before: d.coach.notes.clone(),
            notes: CoachMemory {
                notes: d.coach.notes.clone(),
                ..CoachMemory::default()
            },
            aliases: d
                .coach
                .note_aliases()
                .into_iter()
                .map(|(alias, n)| (alias, n.id.clone()))
                .collect(),
        }
    }

    /// Tool calls left this turn.
    pub fn calls_left(&self) -> u8 {
        MAX_CALLS.saturating_sub(self.calls)
    }

    pub fn proposal(&self) -> Option<&Proposal> {
        self.proposal.as_ref()
    }

    pub(super) fn set_proposal(&mut self, proposal: Option<Proposal>) {
        self.proposal = proposal;
    }

    /// Runs one tool call. Either way the text goes back to the model.
    pub fn run(
        &mut self,
        d: &AppData,
        name: &str,
        arguments: &str,
        now_ms: i64,
        week: Week,
        date: &dyn Fn(i64) -> String,
    ) -> Result<String, String> {
        if self.calls >= MAX_CALLS {
            return Err(format!(
                "That's {MAX_CALLS} tool calls, the most in one turn. Answer with what you have."
            ));
        }
        self.calls += 1;
        let result = match name {
            "week_status" => Ok(week_status(d, &d.athlete(now_ms), now_ms, week, date)),
            "exercise_history" => args(arguments, r#"{"exercise": "Bench Press", "last": 5}"#)
                .and_then(|a| exercise_history(d, &d.athlete(now_ms), now_ms, a, date)),
            "progress" => Ok(progress(d, now_ms, week, date)),
            "propose_change" => self.propose_change(d, arguments, week),
            "add_note" => args::<TextArgs>(arguments, r#"{"text": "Left knee sore on squats"}"#)
                .and_then(|a| self.add_note(&a.text, now_ms)),
            "update_note" => {
                args::<RewriteArgs>(arguments, r#"{"id": "n3", "text": "Left knee fine again"}"#)
                    .and_then(|a| self.update_note(&a.id, &a.text, now_ms))
            }
            "forget_note" => args::<IdArgs>(arguments, r#"{"id": "n3"}"#)
                .and_then(|a| self.forget_note(&a.id, now_ms)),
            _ => Err(format!("No tool called \"{name}\".")),
        };
        result.map(|text| text.trim_end().to_string())
    }

    fn propose_change(
        &mut self,
        d: &AppData,
        arguments: &str,
        week: Week,
    ) -> Result<String, String> {
        if self.proposals >= MAX_PROPOSALS {
            return Err(format!(
                "That's {MAX_PROPOSALS} tries at a change, the most in one turn. Answer with what you have."
            ));
        }
        self.proposals += 1;
        let raw: Value = serde_json::from_str(arguments).unwrap_or(Value::Null);
        if !raw.get("change").is_some_and(Value::is_string) {
            return Err(r#"Arguments must be JSON with "change" set to week, plan, swap, deload or new block, like {"change": "week", "days": 2}."#.into());
        }
        // A week's total, done sessions included, becomes days here: the
        // model often sent the total as days.
        let with_days = match week_total(d, week, &raw) {
            Some(Ok(args)) => Some(args),
            Some(Err(e)) => return Err(format!("This change can't be made: {e}.")),
            None => None,
        };
        let arguments = with_days.as_deref().unwrap_or(arguments);
        let swap = raw.get("change").and_then(Value::as_str) == Some("swap");
        let cant = |e: String| {
            let hint = if swap {
                swap_hint(d, &raw)
            } else {
                String::new()
            };
            format!("This change can't be made: {e}.{hint}")
        };
        let change = parse(arguments).map_err(cant)?;
        let p = d.preview(&change, week).map_err(cant)?;
        if !p.changes {
            return Err(nothing_changes(&change, &p));
        }
        let preview = preview_text(d, &change, &p);
        self.proposal = Some(Proposal::new(d, &change, &p));
        if !matches!(change, Change::Week(_)) {
            return Ok(preview);
        }
        // Athletes often give the week's total, but days counts the sessions
        // left, so the model sees the total its days make.
        let (done, left) = (d.done_this_week(week), p.after.len());
        let total = done + left;
        let noun = if total == 1 { "session" } else { "sessions" };
        Ok(format!(
            "{preview}This week with this change: {done} done and {left} left, {total} {noun} in total."
        ))
    }

    fn short_id(&self, id: &str) -> String {
        self.aliases
            .iter()
            .find(|(_, long)| long == id)
            .map_or_else(|| id.to_string(), |(alias, _)| alias.clone())
    }

    fn note_error(&self, e: NoteError, asked: &str) -> String {
        match e {
            NoteError::Empty => "The note is empty. Write the fact to keep.".into(),
            NoteError::TooLong => {
                format!("Notes hold at most {NOTE_CHARS} characters. Shorten it.")
            }
            NoteError::Duplicate(id) => format!("Already saved as {}.", self.short_id(&id)),
            NoteError::Full => format!(
                "There are {MAX_NOTES} notes already, the most allowed. Forget or update one first."
            ),
            NoteError::Unknown => {
                let live: Vec<&str> = self
                    .aliases
                    .iter()
                    .filter(|(_, id)| self.notes.live_notes().any(|n| &n.id == id))
                    .map(|(alias, _)| alias.as_str())
                    .collect();
                if live.is_empty() {
                    format!("Unknown note id \"{asked}\". There are no notes.")
                } else {
                    format!(
                        "Unknown note id \"{asked}\". Note ids: {}.",
                        live.join(", ")
                    )
                }
            }
        }
    }

    /// The note id behind a short id, if the note is still in force.
    fn note_id(&self, short: &str) -> Option<String> {
        let short = short.trim().trim_matches(['[', ']']).to_ascii_lowercase();
        self.aliases
            .iter()
            .find(|(alias, _)| *alias == short)
            .map(|(_, id)| id.clone())
            .filter(|id| self.notes.live_notes().any(|n| &n.id == id))
    }

    fn add_note(&mut self, text: &str, now_ms: i64) -> Result<String, String> {
        let next = format!("n{}", self.aliases.len() + 1);
        // A placeholder id: the app names the note when it saves it.
        let mut new_id = || format!("new {next}");
        match self.notes.add_note(text, now_ms, &mut new_id) {
            Ok(id) => {
                self.aliases.push((next.clone(), id));
                Ok(format!("Saved as {next}."))
            }
            Err(e) => Err(self.note_error(e, text)),
        }
    }

    fn update_note(&mut self, short: &str, text: &str, now_ms: i64) -> Result<String, String> {
        let Some(id) = self.note_id(short) else {
            return Err(self.note_error(NoteError::Unknown, short));
        };
        match self.notes.update_note(&id, text, now_ms) {
            Ok(()) => Ok(format!("Updated {}.", self.short_id(&id))),
            Err(e) => Err(self.note_error(e, short)),
        }
    }

    fn forget_note(&mut self, short: &str, now_ms: i64) -> Result<String, String> {
        let Some(id) = self.note_id(short) else {
            return Err(self.note_error(NoteError::Unknown, short));
        };
        self.notes.forget_note(&id, now_ms);
        Ok(format!("Forgot {}.", self.short_id(&id)))
    }

    /// The note changes to make when the turn finishes: what differs between
    /// the notes as the turn found them and as the tools left them.
    pub fn note_ops(&self) -> Vec<NoteOp> {
        self.notes
            .notes
            .iter()
            .filter_map(|n| match self.before.iter().find(|b| b.id == n.id) {
                None if !n.deleted => Some(NoteOp::Add(n.text.clone())),
                Some(b) if n.deleted && !b.deleted => Some(NoteOp::Forget(n.id.clone())),
                Some(b) if !n.deleted && n.text != b.text => Some(NoteOp::Update {
                    id: n.id.clone(),
                    text: n.text.clone(),
                }),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::{Change, Tweak};
    use crate::memory::Note;
    use crate::testkit::{DAY, NOW, athlete, date, week};

    fn run(t: &mut Tools, d: &AppData, name: &str, args: &str) -> Result<String, String> {
        t.run(d, name, args, NOW, week(), &date)
    }

    fn once(d: &AppData, name: &str, args: &str) -> Result<String, String> {
        run(&mut Tools::new(d), d, name, args)
    }

    #[test]
    fn week_status_gives_the_block_week_the_sessions_left_and_the_sets_per_muscle() {
        let d = athlete(3, 1);
        let s = once(&d, "week_status", "{}").unwrap();
        for part in [
            "Training block: week 4 of 6; week 6 is the deload.\n",
            "This week, since Monday: done Upper A (7 Dec 2026); left Lower A, Upper B, Lower B.\n",
            "\nSessions left:\nLower A:\n- Back Squat: 3×6–10, RIR 1–3, rest 2:00 [next: 70 kg × 9]\n",
            "\nUpper B:\n- ",
            "\nHard sets so far this week against the weekly target, and sessions (target 2), per muscle:\n",
            "- Quads: 0 of 10 sets, 0 sessions\n",
        ] {
            assert!(s.contains(part), "lacks {part:?}:\n{s}");
        }
        assert_eq!(once(&d, "week_status", ""), Ok(s), "arguments are ignored");
    }

    #[test]
    fn progress_after_a_break_says_when_the_last_workout_was() {
        let mut d = athlete(3, 1);
        for w in &mut d.logs {
            w.started_ms -= 10 * 7 * DAY;
        }
        let last = date(d.logs.last().unwrap().started_ms);
        let s = once(&d, "progress", "{}").unwrap();
        assert!(
            s.starts_with(&format!("The last workout was on {last}, 10 weeks ago. ")),
            "{s}"
        );
        // Not in training, nor for someone who never trained.
        for d in [athlete(4, 1), athlete(0, 0)] {
            let s = once(&d, "progress", "{}").unwrap();
            assert!(!s.contains("The last workout"), "{s}");
        }
    }

    #[test]
    fn progress_gives_each_lifts_trend_and_the_weekly_work() {
        let s = once(&athlete(4, 1), "progress", "{}").unwrap();
        for part in [
            "Estimated max over the last 8 weeks, first to latest workout, deload weeks left out:\n",
            "- Bench Press: 80 kg → 80 kg over 4 workouts, no new best in the last 3\n",
            "\nWorkouts a week, oldest week first: 4, 4, 4, 4 (the plan has 4).\n",
            "Average hard sets a week over them, against the target: Chest ",
        ] {
            assert!(s.contains(part), "lacks {part:?}:\n{s}");
        }
        assert!(s.len() < 6_000, "within the Worker's limit: {}", s.len());
    }

    #[test]
    fn every_listed_tool_runs() {
        let d = athlete(3, 1);
        for name in NAMES {
            let said = once(&d, name, "{}").unwrap_or_else(|e| e);
            assert!(!said.starts_with("No tool called"), "{name}: {said}");
        }
        assert_eq!(
            once(&d, "apply_change", "{}"),
            Err("No tool called \"apply_change\".".into())
        );
    }

    #[test]
    fn week_status_shows_a_changed_weeks_own_sessions() {
        let mut d = athlete(3, 1);
        let two = Change::Week(Tweak {
            days: Some(2),
            ..Tweak::default()
        });
        d.apply_change(&two, week()).unwrap();
        let s = once(&d, "week_status", "{}").unwrap();
        assert!(
            s.contains("This week, since Monday (changed for this week only): done Upper A (7 Dec 2026); left Full Body A, Full Body B.\n"),
            "{s}"
        );
        assert!(s.contains("\nSessions left:\nFull Body A:\n- "), "{s}");
    }

    #[test]
    fn exercise_history_gives_the_sets_newest_first_then_the_next_target_and_why() {
        let d = athlete(3, 2);
        let sets = "70 kg x 8 (2 in reserve), 70 kg x 8 (2 in reserve), 70 kg x 8 (2 in reserve)";
        assert_eq!(
            once(
                &d,
                "exercise_history",
                r#"{"exercise":"Back Squat","last":2}"#
            ),
            Ok(format!(
                "Back Squat, newest first:\n- 8 Dec 2026, Lower A: {sets}\n- 1 Dec 2026, Lower A: {sets}\nNext time in Lower A: Target: 70 kg × 9, one more rep than last time."
            ))
        );
    }

    #[test]
    fn exercise_history_says_why_a_target_is_lighter_after_a_break() {
        // The same squats, the last 10 weeks before now.
        let mut d = athlete(3, 2);
        for w in &mut d.logs {
            w.started_ms -= 10 * 7 * DAY;
        }
        let s = once(
            &d,
            "exercise_history",
            r#"{"exercise":"Back Squat","last":1}"#,
        )
        .unwrap();
        assert!(
            s.ends_with("Next time in Lower A: Target: 62.5 kg × 8. First time in 10 weeks: 11% lighter to ease back in."),
            "{s}"
        );
    }

    #[test]
    fn exercise_history_keeps_last_between_1_and_10() {
        let d = athlete(3, 2);
        let workouts = |args: &str| {
            let s = once(&d, "exercise_history", args).unwrap();
            s.lines().filter(|l| l.starts_with("- ")).count()
        };
        assert_eq!(workouts(r#"{"exercise":"Back Squat","last":0}"#), 1);
        assert_eq!(workouts(r#"{"exercise":"Back Squat","last":99}"#), 4);
        assert_eq!(workouts(r#"{"exercise":"Back Squat"}"#), 4);
    }

    #[test]
    fn exercise_history_reads_names_loosely_and_lists_the_plan_on_a_miss() {
        let d = athlete(3, 2);
        let s = once(&d, "exercise_history", r#"{"exercise":"back squats"}"#).unwrap();
        assert!(
            s.starts_with("Back Squat, newest first:\n- 8 Dec 2026"),
            "{s}"
        );
        let miss = once(&d, "exercise_history", r#"{"exercise":"Zercher Squat"}"#).unwrap_err();
        assert!(
            miss.starts_with(
                "Unknown exercise \"Zercher Squat\". In the plan: Bench Press, Lat Pulldown, "
            ),
            "{miss}"
        );
        assert!(
            miss.contains(", Back Squat, ") && miss.ends_with('.'),
            "{miss}"
        );
        assert_eq!(
            once(&d, "exercise_history", r#"{"name":"Bench Press"}"#),
            Err(r#"Arguments must be JSON like {"exercise": "Bench Press", "last": 5}."#.into())
        );
    }

    #[test]
    fn exercise_history_without_workouts_or_outside_the_plan() {
        let d = athlete(0, 0);
        assert_eq!(
            once(&d, "exercise_history", r#"{"exercise":"Back Squat"}"#),
            Ok("No workouts with Back Squat logged yet.\nNext time in Lower A: First time: pick a weight you can lift 6–10 times with 1–3 reps left in reserve.".into())
        );
        assert_eq!(
            once(&d, "exercise_history", r#"{"exercise":"Cable Fly"}"#),
            Ok("No workouts with Cable Fly logged yet.\nCable Fly isn't in the plan, so it has no next target.".into())
        );
    }

    #[test]
    fn propose_change_returns_what_the_athlete_will_see_and_keeps_it() {
        let d = athlete(3, 1);
        let mut t = Tools::new(&d);
        let s = run(
            &mut t,
            &d,
            "propose_change",
            r#"{"change":"week","days":2}"#,
        )
        .unwrap();
        for part in [
            "Proposed. The athlete sees this with an Apply button, and nothing changes until they tap it.\n\
             Change this week\n\
             For the rest of this week: 2 sessions instead of 3. Your usual plan comes back next week.\n\
             Before:\n- Lower A (",
            " sets): Back Squat, Romanian Deadlift, Seated Leg Curl, Barbell Hip Thrust, Leg Extension, Standing Calf Raise, Cable Crunch\n",
            "\nAfter:\n- Full Body A (",
            "\nWeekly hard sets that change:\n- ",
        ] {
            assert!(s.contains(part), "lacks {part:?}:\n{s}");
        }
        // The last line is for the model only; the card the checker sees stops before it.
        let (card, total) = s.rsplit_once('\n').unwrap();
        assert_eq!(
            total,
            "This week with this change: 1 done and 2 left, 3 sessions in total."
        );
        assert_eq!(
            t.proposal(),
            Some(&Proposal {
                json: r#"{"change":"week","days":2}"#.into(),
                preview: card.to_string(),
            })
        );
    }

    #[test]
    fn a_week_change_gives_the_week_s_total() {
        // "One extra session, five in total" with 1 done is days 4. The total
        // shows the model when it took the athlete's total for days.
        let d = athlete(3, 1);
        let s = once(&d, "propose_change", r#"{"change":"week","days":5}"#).unwrap();
        assert!(
            s.ends_with("\nThis week with this change: 1 done and 5 left, 6 sessions in total."),
            "{s}"
        );
        let plan = once(&d, "propose_change", r#"{"change":"plan","days":3}"#).unwrap();
        assert!(!plan.contains("in total"), "{plan}");
    }

    #[test]
    fn a_week_change_can_give_the_week_s_total_instead_of_days() {
        // Given "five in total" with 1 done, the model sent days 5 in 1 to 2
        // of 3 runs (changes 5 and 6), so the engine does the sum.
        let d = athlete(3, 1);
        let mut t = Tools::new(&d);
        let s = run(
            &mut t,
            &d,
            "propose_change",
            r#"{"change":"week","total":5}"#,
        )
        .unwrap();
        assert!(
            s.ends_with("\nThis week with this change: 1 done and 4 left, 5 sessions in total."),
            "{s}"
        );
        assert_eq!(
            t.proposal().map(|p| p.json.as_str()),
            Some(r#"{"change":"week","days":4}"#)
        );
        for (args, error) in [
            (
                r#"{"change":"week","total":5,"days":4}"#,
                "This change can't be made: give days or total, not both.",
            ),
            (
                r#"{"change":"week","total":1}"#,
                "This change can't be made: 1 session is done this week already, so a total of 1 leaves none to do.",
            ),
            (
                r#"{"change":"week","total":8}"#,
                "This change can't be made: a total of 8 with 1 done leaves 7 to do, and the app plans 1 to 6.",
            ),
            (
                r#"{"change":"plan","total":5}"#,
                "This change can't be made: total is for week changes; for plan, days is sessions a week.",
            ),
        ] {
            assert_eq!(
                once(&d, "propose_change", args),
                Err(error.into()),
                "{args}"
            );
        }
        // A null total is no total, as some models send unused fields.
        let mut nulls = Tools::new(&d);
        run(
            &mut nulls,
            &d,
            "propose_change",
            r#"{"change":"week","days":2,"total":null}"#,
        )
        .unwrap();
        assert_eq!(
            nulls.proposal().map(|p| p.json.as_str()),
            Some(r#"{"change":"week","days":2}"#)
        );
        let mut nulls = Tools::new(&d);
        run(
            &mut nulls,
            &d,
            "propose_change",
            r#"{"change":"week","days":null,"total":5}"#,
        )
        .unwrap();
        assert_eq!(
            nulls.proposal().map(|p| p.json.as_str()),
            Some(r#"{"change":"week","days":4}"#)
        );
        // With none done, the total is days.
        let none_done = once(
            &athlete(3, 0),
            "propose_change",
            r#"{"change":"week","total":2}"#,
        )
        .unwrap();
        assert!(
            none_done
                .ends_with("\nThis week with this change: 0 done and 2 left, 2 sessions in total."),
            "{none_done}"
        );
    }

    #[test]
    fn a_swap_names_the_other_options() {
        let d = athlete(3, 1);
        let s = once(
            &d,
            "propose_change",
            r#"{"change":"swap","from":"Back Squat","to":"Leg Press"}"#,
        )
        .unwrap();
        assert!(
            s.contains("\nLeg Press instead of Back Squat in every session, and in plans made later.\nOther options for Back Squat: "),
            "{s}"
        );
        let others = s.lines().find(|l| l.starts_with("Other options")).unwrap();
        assert!(!others.contains("Leg Press"), "{others}");
        let s = once(
            &d,
            "propose_change",
            r#"{"change":"swap","from":"Back Squat","to":"Hack Squat"}"#,
        )
        .unwrap();
        let others = s.lines().find(|l| l.starts_with("Other options")).unwrap();
        assert!(
            others.contains("Leg Press") && !others.contains("Hack Squat"),
            "only the one chosen is left out, even if another is in the plan already: {others}"
        );
    }

    #[test]
    fn a_change_that_changes_nothing_says_what_to_set_instead() {
        let mut d = athlete(3, 1);
        let mut t = Tools::new(&d);
        let mut nothing = |d: &AppData, args: &str| run(&mut t, d, "propose_change", args);
        assert_eq!(
            nothing(&d, r#"{"change":"week","days":3}"#),
            Err("This changes nothing: 3 sessions are left this week (Lower A, Upper B, Lower B), and this keeps them. To have N sessions instead, set days to N.".into())
        );
        assert_eq!(
            nothing(&d, r#"{"change":"plan","days":4}"#),
            Err("This changes nothing: the plan already has these settings. Set only what should differ from the Settings line.".into())
        );
        d.plan.as_mut().unwrap().start_week = week().number - 5;
        assert_eq!(
            nothing(&d, r#"{"change":"deload"}"#),
            Err("This changes nothing: this week is already the deload week.".into())
        );
        let mut d = athlete(3, 1);
        d.plan.as_mut().unwrap().start_week = week().number;
        let mut t = Tools::new(&d);
        assert_eq!(
            run(&mut t, &d, "propose_change", r#"{"change":"new block"}"#),
            Err("This changes nothing: this block started this week.".into())
        );
        assert_eq!(t.proposal(), None);
    }

    #[test]
    fn a_change_that_cant_be_made_names_the_fix_and_the_options() {
        let d = athlete(3, 1);
        let fails = |args: &str| once(&d, "propose_change", args).unwrap_err();
        assert_eq!(
            fails(r#"{"change":"week","days":9}"#),
            "This change can't be made: days must be 1 to 6."
        );
        assert_eq!(
            fails(r#"{"days":2}"#),
            r#"Arguments must be JSON with "change" set to week, plan, swap, deload or new block, like {"change": "week", "days": 2}."#
        );
        let e = fails(r#"{"change":"swap","from":"Back Squat","to":"Pec Deck"}"#);
        assert!(
            e.starts_with("This change can't be made: Pec Deck can't stand in for Back Squat with your equipment and joints. Options for Back Squat: "),
            "{e}"
        );
        assert!(e.contains("Leg Press"), "{e}");
        let in_plan = ". In the plan: Bench Press, Lat Pulldown, ";
        let e = fails(r#"{"change":"swap","from":"Cable Fly","to":"Bench Press"}"#);
        assert!(
            e.starts_with(&format!(
                "This change can't be made: Cable Fly isn't in your plan{in_plan}"
            )),
            "{e}"
        );
        let e = fails(r#"{"change":"swap","from":"Zercher Squat"}"#);
        assert!(
            e.starts_with(&format!("This change can't be made: it names an unknown exercise, \"Zercher Squat\"{in_plan}")),
            "{e}"
        );
    }

    #[test]
    fn the_last_change_that_worked_is_the_one_the_athlete_sees() {
        let d = athlete(3, 1);
        let mut t = Tools::new(&d);
        let kept = |t: &Tools| t.proposal().map(|p| p.json.clone());
        run(
            &mut t,
            &d,
            "propose_change",
            r#"{"change":"week","days":2}"#,
        )
        .unwrap();
        run(
            &mut t,
            &d,
            "propose_change",
            r#"{"change":"week","days":9}"#,
        )
        .unwrap_err();
        assert_eq!(kept(&t).as_deref(), Some(r#"{"change":"week","days":2}"#));
        run(&mut t, &d, "propose_change", r#"{"change":"deload"}"#).unwrap();
        assert_eq!(kept(&t).as_deref(), Some(r#"{"change":"deload"}"#));
    }

    #[test]
    fn a_turn_allows_6_tool_calls_and_3_changes() {
        let d = athlete(3, 1);
        let mut t = Tools::new(&d);
        assert_eq!(t.calls_left(), 6);
        for _ in 0..3 {
            run(&mut t, &d, "propose_change", r#"{"change":"deload"}"#).unwrap();
        }
        assert_eq!(
            run(&mut t, &d, "propose_change", r#"{"change":"deload"}"#),
            Err(
                "That's 3 tries at a change, the most in one turn. Answer with what you have."
                    .into()
            )
        );
        assert_eq!(t.calls_left(), 2);
        run(&mut t, &d, "week_status", "{}").unwrap();
        assert_eq!(
            run(&mut t, &d, "dance", "{}"),
            Err("No tool called \"dance\".".into())
        );
        assert_eq!(t.calls_left(), 0);
        assert_eq!(
            run(&mut t, &d, "week_status", "{}"),
            Err("That's 6 tool calls, the most in one turn. Answer with what you have.".into())
        );
        assert_eq!(t.calls_left(), 0);
    }

    fn with_notes(texts: &[&str]) -> AppData {
        let mut d = athlete(0, 0);
        for (i, text) in texts.iter().enumerate() {
            d.coach.notes.push(Note {
                id: format!("id{i}"),
                text: (*text).into(),
                updated_ms: 0,
                deleted: false,
            });
        }
        d
    }

    #[test]
    fn a_new_note_gets_the_next_short_id_and_is_saved_when_the_turn_ends() {
        let d = with_notes(&["Left knee sore on squats"]);
        let mut t = Tools::new(&d);
        assert_eq!(
            run(
                &mut t,
                &d,
                "add_note",
                r#"{"text":" Trains at home on Sundays "}"#
            ),
            Ok("Saved as n2.".into())
        );
        assert_eq!(d.coach.live_notes().count(), 1, "nothing saved yet");
        assert_eq!(
            t.note_ops(),
            [NoteOp::Add("Trains at home on Sundays".into())]
        );
    }

    #[test]
    fn a_note_that_cant_be_saved_says_why() {
        let d = with_notes(&["Left knee sore on squats"]);
        let add = |text: &str| {
            once(
                &d,
                "add_note",
                &serde_json::json!({ "text": text }).to_string(),
            )
        };
        assert_eq!(
            add("  "),
            Err("The note is empty. Write the fact to keep.".into())
        );
        assert_eq!(
            add(&"x".repeat(201)),
            Err("Notes hold at most 200 characters. Shorten it.".into())
        );
        assert_eq!(
            add("Left knee sore on squats"),
            Err("Already saved as n1.".into())
        );
        let full: Vec<String> = (0..40).map(|i| format!("Fact {i}")).collect();
        let d = with_notes(&full.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(
            once(&d, "add_note", r#"{"text":"One more"}"#),
            Err("There are 40 notes already, the most allowed. Forget or update one first.".into())
        );
        assert_eq!(
            once(&d, "add_note", r#"{"note":"One more"}"#),
            Err(r#"Arguments must be JSON like {"text": "Left knee sore on squats"}."#.into())
        );
    }

    #[test]
    fn update_and_forget_take_the_short_ids_and_list_them_when_one_is_unknown() {
        let d = with_notes(&["Left knee sore on squats", "Trains at home on Sundays"]);
        let mut t = Tools::new(&d);
        assert_eq!(
            run(
                &mut t,
                &d,
                "update_note",
                r#"{"id":"n1","text":"Left knee fine again"}"#
            ),
            Ok("Updated n1.".into())
        );
        assert_eq!(
            run(&mut t, &d, "forget_note", r#"{"id":"[N2]"}"#),
            Ok("Forgot n2.".into())
        );
        assert_eq!(
            run(&mut t, &d, "forget_note", r#"{"id":"n2"}"#),
            Err("Unknown note id \"n2\". Note ids: n1.".into())
        );
        assert_eq!(
            run(&mut t, &d, "update_note", r#"{"id":"n9","text":"x"}"#),
            Err("Unknown note id \"n9\". Note ids: n1.".into())
        );
        assert_eq!(
            t.note_ops(),
            [
                NoteOp::Update {
                    id: "id0".into(),
                    text: "Left knee fine again".into()
                },
                NoteOp::Forget("id1".into()),
            ]
        );
        assert_eq!(
            once(&athlete(0, 0), "forget_note", r#"{"id":"n1"}"#),
            Err("Unknown note id \"n1\". There are no notes.".into())
        );
        assert_eq!(
            once(&d, "update_note", r#"{"id":"n1"}"#),
            Err(
                r#"Arguments must be JSON like {"id": "n3", "text": "Left knee fine again"}."#
                    .into()
            )
        );
    }

    #[test]
    fn short_ids_stay_fixed_for_the_turn_and_note_ops_net_out() {
        let d = with_notes(&["A", "B", "C"]);
        let mut t = Tools::new(&d);
        let mut call = |name: &str, args: &str| run(&mut t, &d, name, args);
        call("forget_note", r#"{"id":"n1"}"#).unwrap();
        assert_eq!(
            call("update_note", r#"{"id":"n3","text":"C2"}"#),
            Ok("Updated n3.".into())
        );
        assert_eq!(
            call("add_note", r#"{"text":"D"}"#),
            Ok("Saved as n4.".into())
        );
        assert_eq!(
            call("update_note", r#"{"id":"n4","text":"D2"}"#),
            Ok("Updated n4.".into())
        );
        assert_eq!(
            call("add_note", r#"{"text":"E"}"#),
            Ok("Saved as n5.".into())
        );
        assert_eq!(
            call("forget_note", r#"{"id":"n5"}"#),
            Ok("Forgot n5.".into())
        );
        assert_eq!(
            t.note_ops(),
            [
                NoteOp::Forget("id0".into()),
                NoteOp::Update {
                    id: "id2".into(),
                    text: "C2".into()
                },
                NoteOp::Add("D2".into()),
            ]
        );
    }

    #[test]
    fn the_tools_state_survives_a_round_trip_through_json() {
        let d = with_notes(&["A"]);
        let mut t = Tools::new(&d);
        run(&mut t, &d, "add_note", r#"{"text":"B"}"#).unwrap();
        run(&mut t, &d, "propose_change", r#"{"change":"deload"}"#).unwrap();
        let back: Tools = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(back, t);
    }
}
