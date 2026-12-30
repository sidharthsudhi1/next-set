//! What the coach remembers between conversations, and merging two copies of
//! the app data (this phone and the cloud backup) without losing anything.
//!
//! Workouts, notes, chat messages and body entries are merged item by item,
//! so two devices used offline both keep their entries. Everything else
//! (settings, plan, rotation, workout in progress) comes from whichever copy
//! changed last.

use crate::body::BodyEntry;
use crate::data::AppData;
use crate::log::WorkoutLog;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Notes the coach keeps; older ones are merged or dropped by the coach.
pub const MAX_NOTES: usize = 40;
pub const NOTE_CHARS: usize = 200;
/// Chat messages kept on the phone and in the backup, oldest dropped first.
pub const MAX_CHAT: usize = 1000;
/// A forgotten note is remembered as forgotten this long, so another device's
/// older copy can't bring it back, then dropped.
const TOMBSTONE_MS: i64 = 90 * 24 * 60 * 60 * 1000;

/// A lasting fact from a conversation: an injury, a schedule limit, a preference.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub text: String,
    pub updated_ms: i64,
    /// Forgotten: kept as a marker so merging doesn't revive it.
    #[serde(default)]
    pub deleted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speaker {
    Athlete,
    Coach,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub at_ms: i64,
    pub from: Speaker,
    pub text: String,
}

/// Why a note can't be saved.
#[derive(Clone, Debug, PartialEq)]
pub enum NoteError {
    Empty,
    /// More than `NOTE_CHARS` characters.
    TooLong,
    /// The same text is already a note in force, with this id.
    Duplicate(String),
    /// `MAX_NOTES` notes are in force already.
    Full,
    /// No note in force has this id.
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CoachMemory {
    #[serde(default)]
    pub notes: Vec<Note>,
    /// Every exchange, oldest first. Each message has an id and a time, so a
    /// search over old chats can be added later without changing this format.
    #[serde(default)]
    pub chat: Vec<ChatMessage>,
    /// Ids of coach messages whose proposed change was applied.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applied: Vec<String>,
    /// Ids of coach messages whose proposed change was dismissed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dismissed: Vec<String>,
    /// Ids of coach messages whose applied change was undone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub undone: Vec<String>,
}

/// What the athlete did with a proposed change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Waiting,
    Dismissed,
    Applied,
    Undone,
}

fn push_once(list: &mut Vec<String>, id: &str) {
    if !list.iter().any(|a| a == id) {
        list.push(id.to_string());
    }
}

impl CoachMemory {
    /// Notes in force, oldest first.
    pub fn live_notes(&self) -> impl Iterator<Item = &Note> {
        self.notes.iter().filter(|n| !n.deleted)
    }

    /// Notes saved or changed by the reply sent at `at_ms`: the app saves a
    /// turn's notes and its reply with the same time.
    pub fn notes_from(&self, at_ms: i64) -> impl Iterator<Item = &Note> {
        self.live_notes().filter(move |n| n.updated_ms == at_ms)
    }

    pub fn add_message(&mut self, msg: ChatMessage) {
        self.chat.push(msg);
        let extra = self.chat.len().saturating_sub(MAX_CHAT);
        self.chat.drain(..extra);
        self.drop_stale_marks();
    }

    /// Marks the change proposed in message `id` as applied.
    pub fn mark_applied(&mut self, id: &str) {
        push_once(&mut self.applied, id);
    }

    pub fn is_applied(&self, id: &str) -> bool {
        self.applied.iter().any(|a| a == id)
    }

    pub fn mark_dismissed(&mut self, id: &str) {
        push_once(&mut self.dismissed, id);
    }

    pub fn mark_undone(&mut self, id: &str) {
        push_once(&mut self.undone, id);
    }

    /// What became of the change proposed in message `id`. The marks only
    /// add up, so merging two copies can't bring an earlier state back:
    /// undone beats applied, and applied beats dismissed.
    pub fn decision(&self, id: &str) -> Decision {
        let has = |list: &[String]| list.iter().any(|a| a == id);
        if has(&self.undone) {
            Decision::Undone
        } else if has(&self.applied) {
            Decision::Applied
        } else if has(&self.dismissed) {
            Decision::Dismissed
        } else {
            Decision::Waiting
        }
    }

    /// Forgets the marks of messages no longer kept.
    fn drop_stale_marks(&mut self) {
        let chat = &self.chat;
        let kept = |id: &String| chat.iter().any(|m| &m.id == id);
        self.applied.retain(kept);
        self.dismissed.retain(kept);
        self.undone.retain(kept);
    }

    pub fn forget_note(&mut self, id: &str, now_ms: i64) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.deleted = true;
            n.updated_ms = now_ms;
        }
    }

    /// Replaces the notes with the coach's updated list. Unchanged notes keep
    /// their id; dropped ones are marked forgotten; `new_id` names new ones.
    pub fn apply_notes(
        &mut self,
        texts: &[String],
        now_ms: i64,
        new_id: &mut dyn FnMut() -> String,
    ) {
        let mut wanted: Vec<String> = Vec::new();
        for t in texts {
            let t: String = t.trim().chars().take(NOTE_CHARS).collect();
            if !t.is_empty() && !wanted.contains(&t) && wanted.len() < MAX_NOTES {
                wanted.push(t);
            }
        }
        for n in self.notes.iter_mut().filter(|n| !n.deleted) {
            if !wanted.contains(&n.text) {
                n.deleted = true;
                n.updated_ms = now_ms;
            }
        }
        for t in wanted {
            if !self.notes.iter().any(|n| !n.deleted && n.text == t) {
                self.notes.push(Note {
                    id: new_id(),
                    text: t,
                    updated_ms: now_ms,
                    deleted: false,
                });
            }
        }
        self.prune(now_ms);
    }

    /// Short ids for the notes in force, oldest first: "n1", "n2"… The coach
    /// uses these within one turn: they cost fewer tokens than the long ids
    /// and are harder to copy wrong.
    pub fn note_aliases(&self) -> Vec<(String, &Note)> {
        self.live_notes()
            .enumerate()
            .map(|(i, n)| (format!("n{}", i + 1), n))
            .collect()
    }

    /// Saves a new note and returns its id. `new_id` is called only when the
    /// note is saved.
    pub fn add_note(
        &mut self,
        text: &str,
        now_ms: i64,
        new_id: &mut dyn FnMut() -> String,
    ) -> Result<String, NoteError> {
        let text = self.note_text(text, None)?;
        if self.live_notes().count() >= MAX_NOTES {
            return Err(NoteError::Full);
        }
        let id = new_id();
        self.notes.push(Note {
            id: id.clone(),
            text,
            updated_ms: now_ms,
            deleted: false,
        });
        self.prune(now_ms);
        Ok(id)
    }

    /// Rewrites the note in force with this id.
    pub fn update_note(&mut self, id: &str, text: &str, now_ms: i64) -> Result<(), NoteError> {
        let i = self
            .notes
            .iter()
            .position(|n| n.id == id && !n.deleted)
            .ok_or(NoteError::Unknown)?;
        let text = self.note_text(text, Some(id))?;
        self.notes[i].text = text;
        self.notes[i].updated_ms = now_ms;
        Ok(())
    }

    /// `text` trimmed, when it can be a note: not empty, not too long, and not
    /// the text of another note in force (`except` is the one being rewritten).
    fn note_text(&self, text: &str, except: Option<&str>) -> Result<String, NoteError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(NoteError::Empty);
        }
        if text.chars().count() > NOTE_CHARS {
            return Err(NoteError::TooLong);
        }
        match self
            .live_notes()
            .find(|n| n.text == text && Some(n.id.as_str()) != except)
        {
            Some(n) => Err(NoteError::Duplicate(n.id.clone())),
            None => Ok(text.to_string()),
        }
    }

    fn prune(&mut self, now_ms: i64) {
        self.notes
            .retain(|n| !n.deleted || now_ms - n.updated_ms < TOMBSTONE_MS);
    }
}

/// Merges two copies of the app data. Workouts are matched by start time,
/// notes and messages by id; the rest comes from the copy changed last.
pub fn merge(local: &AppData, remote: &AppData, now_ms: i64) -> AppData {
    let (base, other) = if remote.updated_ms > local.updated_ms {
        (remote, local)
    } else {
        (local, remote)
    };
    let mut out = base.clone();

    // Workouts: the later edit wins, then the base copy's version. A workout
    // deleted on either side stays deleted.
    let deleted: BTreeSet<i64> = local
        .deleted_logs
        .iter()
        .chain(&remote.deleted_logs)
        .copied()
        .collect();
    let mut logs: BTreeMap<i64, &WorkoutLog> = BTreeMap::new();
    for w in other.logs.iter().chain(&base.logs) {
        match logs.get(&w.started_ms) {
            Some(seen) if seen.edited_ms > w.edited_ms => {}
            _ => {
                logs.insert(w.started_ms, w);
            }
        }
    }
    out.logs = logs
        .into_values()
        .filter(|w| !deleted.contains(&w.started_ms))
        .cloned()
        .collect();
    out.deleted_logs = deleted.into_iter().collect();

    // Body entries never change once added, only get deleted.
    let mut body: BTreeMap<&str, BodyEntry> = BTreeMap::new();
    for e in local.body.iter().chain(&remote.body) {
        body.entry(&e.id)
            .and_modify(|seen| seen.deleted |= e.deleted)
            .or_insert_with(|| e.clone());
    }
    let mut body: Vec<BodyEntry> = body.into_values().collect();
    body.sort_by(|a, b| a.at_ms.cmp(&b.at_ms).then(a.id.cmp(&b.id)));
    out.body = body;

    // Notes: the most recent edit wins, forgetting included.
    let mut notes: BTreeMap<&str, &Note> = BTreeMap::new();
    for n in local.coach.notes.iter().chain(&remote.coach.notes) {
        match notes.get(n.id.as_str()) {
            Some(seen) if seen.updated_ms >= n.updated_ms => {}
            _ => {
                notes.insert(&n.id, n);
            }
        }
    }
    let mut notes: Vec<Note> = notes.into_values().cloned().collect();
    notes.sort_by(|a, b| a.updated_ms.cmp(&b.updated_ms).then(a.id.cmp(&b.id)));
    out.coach.notes = notes;
    out.coach.prune(now_ms);

    let mut chat: BTreeMap<&str, &ChatMessage> = BTreeMap::new();
    for m in local.coach.chat.iter().chain(&remote.coach.chat) {
        chat.entry(&m.id).or_insert(m);
    }
    let mut chat: Vec<ChatMessage> = chat.into_values().cloned().collect();
    chat.sort_by(|a, b| a.at_ms.cmp(&b.at_ms).then(a.id.cmp(&b.id)));
    let extra = chat.len().saturating_sub(MAX_CHAT);
    chat.drain(..extra);
    out.coach.chat = chat;
    // Applied, dismissed or undone on either phone stays so.
    for id in local.coach.applied.iter().chain(&remote.coach.applied) {
        out.coach.mark_applied(id);
    }
    for id in local.coach.dismissed.iter().chain(&remote.coach.dismissed) {
        out.coach.mark_dismissed(id);
    }
    for id in local.coach.undone.iter().chain(&remote.coach.undone) {
        out.coach.mark_undone(id);
    }
    out.coach.drop_stale_marks();

    out.updated_ms = local.updated_ms.max(remote.updated_ms);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::WorkoutLog;
    use crate::program::{Goal, Settings};
    use crate::units::Units;

    const DAY: i64 = 24 * 60 * 60 * 1000;

    fn workout(started_ms: i64, name: &str) -> WorkoutLog {
        WorkoutLog {
            started_ms,
            session_index: 0,
            session_name: name.into(),
            exercises: Vec::new(),
            readiness: None,
            deload: false,
            edited_ms: 0,
            warmed_up: false,
            ended_ms: 0,
        }
    }

    fn note(id: &str, text: &str, at: i64) -> Note {
        Note {
            id: id.into(),
            text: text.into(),
            updated_ms: at,
            deleted: false,
        }
    }

    fn msg(id: &str, at_ms: i64, text: &str) -> ChatMessage {
        ChatMessage {
            id: id.into(),
            at_ms,
            from: Speaker::Athlete,
            text: text.into(),
        }
    }

    fn ids(n: &[Note]) -> Vec<(&str, bool)> {
        n.iter().map(|n| (n.id.as_str(), n.deleted)).collect()
    }

    #[test]
    fn the_notes_a_reply_saved_are_found_until_they_change() {
        let mut c = CoachMemory::default();
        let mut ids = ["a", "b"].into_iter();
        let mut id = || ids.next().unwrap().to_string();
        c.add_note("Trains at 6 am", 100, &mut id).unwrap();
        c.add_note("Left knee sore", 200, &mut id).unwrap();
        let from =
            |c: &CoachMemory, at| c.notes_from(at).map(|n| n.text.clone()).collect::<Vec<_>>();
        assert_eq!(from(&c, 200), ["Left knee sore"]);
        c.forget_note("b", 300);
        assert!(from(&c, 200).is_empty() && from(&c, 300).is_empty());
        assert_eq!(from(&c, 100), ["Trains at 6 am"]);
    }

    #[test]
    fn workouts_from_both_devices_are_kept_in_order() {
        let a = AppData {
            logs: vec![workout(1, "A1"), workout(3, "A3")],
            ..AppData::default()
        };
        let b = AppData {
            logs: vec![workout(2, "B2"), workout(3, "B3")],
            updated_ms: 10,
            ..AppData::default()
        };
        let m = merge(&a, &b, 100);
        let names: Vec<_> = m.logs.iter().map(|w| w.session_name.as_str()).collect();
        // Same start time on both: the copy changed last (b) wins.
        assert_eq!(names, ["A1", "B2", "B3"]);
    }

    #[test]
    fn an_edited_workout_beats_the_old_copy_and_a_deleted_one_stays_gone() {
        let a = AppData {
            logs: vec![
                workout(1, "Upper A"),
                workout(2, "Lower A"),
                workout(3, "Upper B"),
            ],
            updated_ms: 50,
            ..AppData::default()
        };
        // The other phone renamed one workout and deleted another, but its
        // settings are older, so it isn't the base copy.
        let mut b = a.clone();
        b.updated_ms = 10;
        b.logs[0].session_name = "Upper A, edited".into();
        b.logs[0].edited_ms = 20;
        b.delete_log(2);
        for m in [merge(&a, &b, 100), merge(&b, &a, 100)] {
            let names: Vec<_> = m.logs.iter().map(|w| w.session_name.as_str()).collect();
            assert_eq!(names, ["Upper A, edited", "Upper B"]);
            assert_eq!(m.deleted_logs, [2]);
        }
    }

    #[test]
    fn body_entries_from_both_phones_are_kept_and_deletes_win() {
        use crate::body::{BodyEntry, Measure};
        let entry = |id: &str, at_ms: i64| BodyEntry {
            id: id.into(),
            at_ms,
            measure: Measure::Bodyweight,
            value: 80.0,
            deleted: false,
        };
        let mut a = AppData::default();
        a.add_body(entry("x", 2));
        a.add_body(entry("y", 3));
        let mut b = a.clone();
        b.add_body(entry("z", 1));
        a.delete_body("x");
        for m in [merge(&a, &b, 10), merge(&b, &a, 10)] {
            let ids: Vec<_> = m.body.iter().map(|e| (e.id.as_str(), e.deleted)).collect();
            assert_eq!(ids, [("z", false), ("x", true), ("y", false)]);
        }
    }

    #[test]
    fn settings_come_from_the_copy_changed_last() {
        let mut a = AppData::default();
        a.settings.goal = Goal::Strength;
        a.updated_ms = 50;
        let b = AppData {
            settings: Settings {
                days: 3,
                ..Settings::default()
            },
            updated_ms: 40,
            ..AppData::default()
        };
        let m = merge(&a, &b, 100);
        assert_eq!(m.settings.goal, Goal::Strength);
        assert_eq!(m.settings.days, Settings::default().days);
        assert_eq!(m.updated_ms, 50);
        assert_eq!(merge(&b, &a, 100).settings.goal, Goal::Strength);
    }

    #[test]
    fn units_come_from_the_copy_changed_last() {
        let mut a = AppData::default();
        a.settings.units = Units::Imperial;
        a.updated_ms = 50;
        let b = AppData {
            updated_ms: 40,
            ..AppData::default()
        };
        assert_eq!(merge(&a, &b, 100).settings.units, Units::Imperial);
        assert_eq!(merge(&b, &a, 100).settings.units, Units::Imperial);
        a.updated_ms = 30;
        assert_eq!(merge(&a, &b, 100).settings.units, Units::Metric);
        assert_eq!(merge(&b, &a, 100).settings.units, Units::Metric);
    }

    #[test]
    fn a_new_phone_takes_everything_from_the_backup() {
        let cloud = AppData {
            logs: vec![workout(5, "Upper A")],
            coach: CoachMemory {
                notes: vec![note("n1", "Left knee sore on squats", 5)],
                chat: vec![msg("m1", 5, "hi")],
                applied: vec!["m1".into()],
                ..CoachMemory::default()
            },
            next_session: 2,
            updated_ms: 5,
            ..AppData::default()
        };
        let m = merge(&AppData::default(), &cloud, 10);
        assert_eq!(m, cloud);
    }

    #[test]
    fn forgetting_a_note_survives_an_older_copy() {
        let mut a = AppData::default();
        a.coach.notes = vec![note("n1", "Knee sore", 1)];
        let mut b = a.clone();
        b.coach.forget_note("n1", 5);
        assert_eq!(ids(&merge(&a, &b, 10).coach.notes), [("n1", true)]);
        assert_eq!(ids(&merge(&b, &a, 10).coach.notes), [("n1", true)]);
    }

    #[test]
    fn chat_from_both_devices_is_kept_once_in_time_order() {
        let mut a = AppData::default();
        a.coach.chat = vec![msg("x", 1, "one"), msg("y", 3, "three")];
        let mut b = AppData::default();
        b.coach.chat = vec![msg("x", 1, "one"), msg("z", 2, "two")];
        let m = merge(&a, &b, 10);
        let texts: Vec<_> = m.coach.chat.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["one", "two", "three"]);
    }

    #[test]
    fn a_change_applied_on_either_phone_stays_applied() {
        let mut a = AppData::default();
        a.coach.chat = vec![msg("x", 1, "Two days?"), msg("y", 2, "<change>{}</change>")];
        let mut b = a.clone();
        b.coach.mark_applied("y");
        assert!(merge(&a, &b, 10).coach.is_applied("y"));
        assert!(merge(&b, &a, 10).coach.is_applied("y"));
        // A mark for a message that is gone goes too.
        b.coach.mark_applied("gone");
        assert_eq!(merge(&a, &b, 10).coach.applied, ["y"]);
    }

    #[test]
    fn a_proposal_waits_until_it_is_dismissed_applied_or_undone() {
        let mut m = CoachMemory::default();
        assert_eq!(m.decision("y"), Decision::Waiting);
        m.mark_dismissed("y");
        assert_eq!(m.decision("y"), Decision::Dismissed);
        // A dismissed change can still be applied from the chat.
        m.mark_applied("y");
        assert_eq!(m.decision("y"), Decision::Applied);
        m.mark_undone("y");
        assert_eq!(m.decision("y"), Decision::Undone);
        // Marks only add up, so an earlier state never comes back.
        m.mark_dismissed("y");
        m.mark_applied("y");
        assert_eq!(m.decision("y"), Decision::Undone);
        assert_eq!(m.decision("other"), Decision::Waiting);
    }

    #[test]
    fn an_undo_on_one_phone_wins_over_the_apply_on_the_other() {
        let mut a = AppData::default();
        a.coach.chat = vec![msg("x", 1, "Two days?"), msg("y", 2, "<change>{}</change>")];
        a.coach.mark_applied("y");
        // The backup has the apply; this phone then undid it.
        let mut b = a.clone();
        b.coach.mark_undone("y");
        assert_eq!(merge(&a, &b, 10).coach.decision("y"), Decision::Undone);
        assert_eq!(merge(&b, &a, 10).coach.decision("y"), Decision::Undone);
        let mut c = AppData::default();
        c.coach.chat = a.coach.chat.clone();
        c.coach.mark_dismissed("y");
        let fresh = AppData {
            coach: CoachMemory {
                chat: a.coach.chat.clone(),
                ..CoachMemory::default()
            },
            ..AppData::default()
        };
        assert_eq!(
            merge(&fresh, &c, 10).coach.decision("y"),
            Decision::Dismissed
        );
        // Marks for messages that are gone go too.
        c.coach.mark_dismissed("gone");
        c.coach.mark_undone("gone");
        let m = merge(&fresh, &c, 10).coach;
        assert_eq!((m.dismissed, m.undone), (vec!["y".to_string()], Vec::new()));
    }

    #[test]
    fn marks_leave_with_their_messages() {
        let mut m = CoachMemory::default();
        m.add_message(msg("0", 0, "<change>{}</change>"));
        m.mark_dismissed("0");
        m.mark_undone("0");
        for i in 1..=(MAX_CHAT as i64) {
            m.add_message(msg(&i.to_string(), i, "x"));
        }
        assert!(m.dismissed.is_empty() && m.undone.is_empty());
    }

    #[test]
    fn merging_a_copy_with_itself_changes_nothing() {
        let a = AppData {
            logs: vec![workout(1, "A")],
            coach: CoachMemory {
                notes: vec![note("n1", "x", 1)],
                chat: vec![msg("m", 1, "hi")],
                ..CoachMemory::default()
            },
            updated_ms: 7,
            ..AppData::default()
        };
        assert_eq!(merge(&a, &a, 10), a);
    }

    #[test]
    fn apply_notes_keeps_ids_forgets_dropped_and_adds_new() {
        let mut m = CoachMemory {
            notes: vec![note("a", "Knee sore", 1), note("b", "Trains mornings", 1)],
            chat: Vec::new(),
            ..CoachMemory::default()
        };
        let mut n = 0;
        let mut next = || {
            n += 1;
            format!("new{n}")
        };
        m.apply_notes(
            &[
                "Trains mornings".into(),
                " Prefers dumbbells ".into(),
                "".into(),
            ],
            9,
            &mut next,
        );
        let live: Vec<_> = m
            .live_notes()
            .map(|n| (n.id.as_str(), n.text.as_str()))
            .collect();
        assert_eq!(
            live,
            [("b", "Trains mornings"), ("new1", "Prefers dumbbells")]
        );
        assert_eq!(ids(&m.notes)[0], ("a", true));
    }

    #[test]
    fn apply_notes_caps_count_and_length() {
        let mut m = CoachMemory::default();
        let texts: Vec<String> = (0..60)
            .map(|i| format!("{i} {}", "x".repeat(300)))
            .collect();
        let mut n = 0;
        m.apply_notes(&texts, 1, &mut || {
            n += 1;
            n.to_string()
        });
        assert_eq!(m.live_notes().count(), MAX_NOTES);
        assert!(m.live_notes().all(|n| n.text.chars().count() <= NOTE_CHARS));
    }

    #[test]
    fn old_forgotten_notes_are_dropped() {
        let mut m = CoachMemory {
            notes: vec![note("a", "x", 0)],
            chat: Vec::new(),
            ..CoachMemory::default()
        };
        m.forget_note("a", DAY);
        m.apply_notes(&[], 100 * DAY, &mut || "n".into());
        assert!(m.notes.is_empty());
    }

    #[test]
    fn chat_keeps_the_newest_messages() {
        let mut m = CoachMemory::default();
        for i in 0..(MAX_CHAT as i64 + 5) {
            m.add_message(msg(&i.to_string(), i, "x"));
        }
        assert_eq!(m.chat.len(), MAX_CHAT);
        assert_eq!(m.chat[0].id, "5");
    }

    /// Memory holding `notes`.
    fn with(notes: Vec<Note>) -> CoachMemory {
        CoachMemory {
            notes,
            ..CoachMemory::default()
        }
    }

    #[test]
    fn add_note_saves_the_trimmed_text_and_returns_the_new_id() {
        let mut m = with(vec![note("a", "Trains at 6am", 0)]);
        let id = m.add_note("  Left knee sore on squats ", 5, &mut || "b".into());
        assert_eq!(id, Ok("b".to_string()));
        assert_eq!(m.notes[1], note("b", "Left knee sore on squats", 5));
    }

    #[test]
    fn add_note_refuses_empty_too_long_duplicate_and_a_full_list() {
        let mut made = 0;
        let mut new_id = || {
            made += 1;
            format!("new{made}")
        };
        let mut m = with(vec![note("a", "Trains at 6am", 0)]);
        assert_eq!(m.add_note(" \n ", 1, &mut new_id), Err(NoteError::Empty));
        let long = "é".repeat(NOTE_CHARS + 1);
        assert_eq!(m.add_note(&long, 1, &mut new_id), Err(NoteError::TooLong));
        assert_eq!(
            m.add_note(" Trains at 6am", 1, &mut new_id),
            Err(NoteError::Duplicate("a".into()))
        );
        assert!(m.add_note(&"é".repeat(NOTE_CHARS), 1, &mut new_id).is_ok());

        let mut full = with(
            (0..MAX_NOTES)
                .map(|i| note(&i.to_string(), &i.to_string(), 0))
                .collect(),
        );
        assert_eq!(
            full.add_note("one more", 1, &mut new_id),
            Err(NoteError::Full)
        );
        assert_eq!(made, 1, "no id is used up by a refused note");
    }

    #[test]
    fn a_forgotten_note_neither_counts_nor_blocks_its_text() {
        let mut m = with(
            (0..MAX_NOTES)
                .map(|i| note(&i.to_string(), &i.to_string(), 0))
                .collect(),
        );
        m.forget_note("0", 1);
        assert_eq!(
            m.add_note("0", 2, &mut || "new".into()),
            Ok("new".to_string())
        );
        assert_eq!(m.live_notes().count(), MAX_NOTES);
    }

    #[test]
    fn add_note_drops_forgotten_notes_older_than_the_tombstone_time() {
        let mut m = with(vec![note("a", "x", 0)]);
        m.forget_note("a", DAY);
        m.add_note("y", 100 * DAY, &mut || "b".into()).unwrap();
        assert_eq!(ids(&m.notes), [("b", false)]);
    }

    #[test]
    fn update_note_rewrites_a_note_in_force() {
        let mut m = with(vec![
            note("a", "Trains at 6am", 0),
            note("b", "Knee sore", 0),
        ]);
        assert_eq!(m.update_note("b", " Knee fine again ", 7), Ok(()));
        assert_eq!(m.notes[1], note("b", "Knee fine again", 7));
        assert_eq!(m.notes[0], note("a", "Trains at 6am", 0));
        assert_eq!(m.update_note("b", "Knee fine again", 8), Ok(()));
    }

    #[test]
    fn update_note_refuses_an_unknown_or_forgotten_id_and_a_bad_text() {
        let mut m = with(vec![
            note("a", "Trains at 6am", 0),
            note("b", "Knee sore", 0),
        ]);
        m.forget_note("a", 1);
        assert_eq!(m.update_note("zz", "x", 2), Err(NoteError::Unknown));
        assert_eq!(m.update_note("a", "x", 2), Err(NoteError::Unknown));
        assert_eq!(m.update_note("b", "", 2), Err(NoteError::Empty));
        assert_eq!(
            m.update_note("b", &"x".repeat(NOTE_CHARS + 1), 2),
            Err(NoteError::TooLong)
        );
        let mut m = with(vec![
            note("a", "Trains at 6am", 0),
            note("b", "Knee sore", 0),
        ]);
        assert_eq!(
            m.update_note("b", "Trains at 6am", 2),
            Err(NoteError::Duplicate("a".into()))
        );
        assert_eq!(m.notes[1], note("b", "Knee sore", 0));
    }

    #[test]
    fn an_updated_note_beats_the_older_copy_when_merging() {
        let mut local = AppData {
            coach: with(vec![note("a", "Knee sore", 0)]),
            ..AppData::default()
        };
        let remote = local.clone();
        local.coach.update_note("a", "Knee fine again", 5).unwrap();
        let merged = merge(&remote, &local, 6);
        assert_eq!(merged.coach.notes, [note("a", "Knee fine again", 5)]);
    }

    #[test]
    fn note_aliases_number_the_notes_in_force_oldest_first() {
        let mut m = with(vec![
            note("x7", "a", 0),
            note("q2", "b", 1),
            note("k9", "c", 2),
        ]);
        m.forget_note("q2", 3);
        let aliases: Vec<(String, &str)> = m
            .note_aliases()
            .into_iter()
            .map(|(alias, n)| (alias, n.id.as_str()))
            .collect();
        assert_eq!(
            aliases,
            [("n1".to_string(), "x7"), ("n2".to_string(), "k9")]
        );
    }
}
