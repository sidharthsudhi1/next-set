//! Changes the coach can propose in chat: the rest of this week, the plan for
//! good, a swap, or the training block. The coach writes one as JSON at the
//! end of a reply, `<change>{...}</change>`. Nothing changes until the
//! athlete has seen the sessions before and after and taps Apply, and the
//! rules still set every set, rep and weight.

use crate::aim::Aim;
use crate::block::{BLOCK_WEEKS, DELOAD_ADVICE, deload_dose};
use crate::catalog::{Equipment, Exercise, Joint, Muscle, alternatives, exercise};
use crate::data::{AppData, Week, WeekPlan};
use crate::memory::Decision;
use crate::program::{Plan, Session, Settings, generate, rest_of_week};
use crate::volume::{Volume, fmt_sets, logged_volume, plan_volume, sets};
use serde::{Deserialize, Serialize};

const OPEN: &str = "<change>";
const CLOSE: &str = "</change>";
/// Session lengths the Program screen offers.
pub const PLAN_MINUTES: [u16; 4] = [45, 60, 75, 90];

/// Settings to change; what is left out stays. A list replaces the current one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tweak {
    pub days: Option<u8>,
    pub minutes: Option<u16>,
    pub goal: Option<Aim>,
    pub weekly_sets: Option<u8>,
    pub equipment: Option<Vec<Equipment>>,
    pub focus: Option<Vec<Muscle>>,
    pub spare: Option<Vec<Joint>>,
    pub block_weeks: Option<u8>,
}

impl Tweak {
    pub fn apply(&self, s: &Settings) -> Settings {
        let mut out = s.clone();
        if let Some(v) = self.days {
            out.days = v;
        }
        if let Some(v) = self.minutes {
            out.session_minutes = v;
        }
        if let Some(v) = self.goal {
            out.set_aim(v);
        }
        if let Some(v) = self.weekly_sets {
            out.weekly_sets = v;
        }
        if let Some(v) = &self.equipment {
            out.equipment = v.clone();
        }
        if let Some(v) = &self.focus {
            out.focus = v.clone();
        }
        if let Some(v) = &self.spare {
            out.spare = v.clone();
        }
        if let Some(v) = self.block_weeks {
            out.block_weeks = v;
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// The rest of this week only; `days` is how many sessions are left.
    Week(Tweak),
    /// For good: the settings change and the plan is made again.
    Plan(Tweak),
    /// For good: `to` (or the first that suits) replaces `from` everywhere.
    Swap {
        from: &'static str,
        to: Option<&'static str>,
    },
    Deload,
    NewBlock,
}

impl Change {
    pub fn title(&self) -> &'static str {
        match self {
            Change::Week(_) => "Change this week",
            Change::Plan(_) => "Change your plan",
            Change::Swap { .. } => "Swap an exercise",
            Change::Deload => "Deload this week",
            Change::NewBlock => "Start a new block",
        }
    }

    /// Only makes sense in the week it was proposed.
    pub fn this_week_only(&self) -> bool {
        matches!(self, Change::Week(_) | Change::Deload | Change::NewBlock)
    }

    /// The JSON `parse` reads, with only the fields that are set.
    pub fn to_json(&self) -> String {
        let mut m = serde_json::Map::new();
        let mut put = |key: &str, value: serde_json::Value| {
            m.insert(key.into(), value);
        };
        match self {
            Change::Week(t) | Change::Plan(t) => {
                let kind = if matches!(self, Change::Week(_)) {
                    "week"
                } else {
                    "plan"
                };
                put("change", kind.into());
                if let Some(v) = t.days {
                    put("days", v.into());
                }
                if let Some(v) = t.minutes {
                    put("minutes", v.into());
                }
                if let Some(g) = t.goal {
                    put("goal", g.key().into());
                }
                if let Some(v) = t.weekly_sets {
                    put("weekly_sets", v.into());
                }
                if let Some(v) = &t.equipment {
                    put(
                        "equipment",
                        v.iter().map(|e| e.name()).collect::<Vec<_>>().into(),
                    );
                }
                if let Some(v) = &t.focus {
                    put(
                        "focus",
                        v.iter().map(|e| e.name()).collect::<Vec<_>>().into(),
                    );
                }
                if let Some(v) = &t.spare {
                    put(
                        "spare",
                        v.iter().map(|e| e.name()).collect::<Vec<_>>().into(),
                    );
                }
                if let Some(v) = t.block_weeks {
                    put("block_weeks", v.into());
                }
            }
            Change::Swap { from, to } => {
                put("change", "swap".into());
                put("from", exercise_name(from).into());
                if let Some(to) = to {
                    put("to", exercise_name(to).into());
                }
            }
            Change::Deload => put("change", "deload".into()),
            Change::NewBlock => put("change", "new block".into()),
        }
        serde_json::Value::Object(m).to_string()
    }

    /// What the change does in a few words, from the change alone, so it
    /// can't fail on today's data: "this week: 2 more sessions".
    pub fn describe(&self) -> String {
        let said = |what: &str, t: &Tweak, week: bool, otherwise: &str| {
            let words = tweak_words(t, week);
            if words.is_empty() {
                otherwise.to_string()
            } else {
                format!("{what}: {}", words.join("; "))
            }
        };
        match self {
            Change::Week(t) => said("this week", t, true, "this week as planned"),
            Change::Plan(t) => said("the plan", t, false, "the plan as it is"),
            Change::Swap { from, to } => format!(
                "swap {} for {}",
                exercise_name(from),
                to.map_or("an alternative", exercise_name)
            ),
            Change::Deload => "a deload this week".into(),
            Change::NewBlock => "a new block".into(),
        }
    }
}

/// The catalog name for an exercise id, or the id when it isn't there.
fn exercise_name(id: &'static str) -> &'static str {
    exercise(id).map_or(id, |e| e.name)
}

/// A tweak's settings in words, in the order `differences` uses. For this
/// week, `days` is the number of sessions left.
fn tweak_words(t: &Tweak, this_week: bool) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(n) = t.days {
        out.push(match (this_week, n) {
            (true, 1) => "1 more session".to_string(),
            (true, n) => format!("{n} more sessions"),
            (false, n) => format!("{n} days a week"),
        });
    }
    if let Some(m) = t.minutes {
        out.push(format!("{m}-minute sessions"));
    }
    if let Some(g) = t.goal {
        out.push(format!("goal {}", g.phrase()));
    }
    if let Some(n) = t.weekly_sets {
        out.push(format!("{n} sets per muscle a week"));
    }
    if let Some(v) = &t.equipment {
        out.push(if v.is_empty() {
            "bodyweight only".to_string()
        } else {
            format!("equipment: {}", list(v, Equipment::name))
        });
    }
    if let Some(v) = &t.focus {
        out.push(if v.is_empty() {
            "no focus muscles".to_string()
        } else {
            format!("focus: {}", list(v, Muscle::name))
        });
    }
    if let Some(v) = &t.spare {
        out.push(if v.is_empty() {
            "no joints spared".to_string()
        } else {
            format!("sparing: {}", list(v, Joint::name))
        });
    }
    if let Some(n) = t.block_weeks {
        out.push(format!("{n}-week blocks"));
    }
    out
}

/// The reply to show: without the change, and while a reply streams in,
/// without a change that has only begun.
pub fn visible(reply: &str) -> String {
    let Some(start) = reply.find(OPEN) else {
        let partial = (1..OPEN.len())
            .rev()
            .find(|&k| reply.ends_with(&OPEN[..k]))
            .unwrap_or(0);
        return reply[..reply.len() - partial].trim_end().to_string();
    };
    // A code fence around the change goes with it.
    let fence = |t: &str| t.trim().trim_matches('`').trim().to_string();
    let before = fence(&reply[..start]);
    let after = reply[start..]
        .find(CLOSE)
        .map(|end| fence(&reply[start + end + CLOSE.len()..]))
        .unwrap_or_default();
    if after.is_empty() {
        before
    } else {
        format!("{before}\n{after}")
    }
}

/// The change a reply proposes: None when there is none, and the reason
/// when the app can't make it.
pub fn proposed(reply: &str) -> Option<Result<Change, String>> {
    let start = reply.find(OPEN)? + OPEN.len();
    let Some(len) = reply[start..].find(CLOSE) else {
        return Some(Err("it was cut off".into()));
    };
    Some(parse(&reply[start..start + len]))
}

#[derive(Deserialize)]
struct Raw {
    change: String,
    days: Option<u8>,
    minutes: Option<u16>,
    goal: Option<String>,
    weekly_sets: Option<u8>,
    equipment: Option<Vec<String>>,
    focus: Option<Vec<String>>,
    spare: Option<Vec<String>>,
    block_weeks: Option<u8>,
    from: Option<String>,
    to: Option<String>,
}

/// Lower case letters and digits only, and no plural "s", so "Pull-up bar"
/// matches "pull up bar" and "Dumbbell" matches "Dumbbells".
fn norm(name: &str) -> String {
    let s: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    s.strip_suffix('s').map_or(s.clone(), str::to_string)
}

fn named<T: Copy>(
    kind: &str,
    names: &Option<Vec<String>>,
    all: &[T],
    name: fn(T) -> &'static str,
) -> Result<Option<Vec<T>>, String> {
    let Some(names) = names else {
        return Ok(None);
    };
    let mut out = Vec::new();
    for n in names {
        let found = all
            .iter()
            .copied()
            .find(|&v| norm(name(v)) == norm(n))
            .ok_or_else(|| format!("it names an unknown {kind}, \"{n}\""))?;
        out.push(found);
    }
    Ok(Some(out))
}

pub(crate) fn find_exercise(name: &str) -> Result<&'static Exercise, String> {
    exercise(name)
        .or_else(|| {
            crate::catalog::CATALOG
                .iter()
                .find(|e| norm(e.name) == norm(name))
        })
        .ok_or_else(|| format!("it names an unknown exercise, \"{name}\""))
}

fn check(name: &str, value: Option<impl Into<u16> + Copy>, ok: &[u16]) -> Result<(), String> {
    match value.map(Into::into) {
        Some(v) if !ok.contains(&v) => Err(format!(
            "{name} must be {}",
            match ok {
                [lo, .., hi] if ok.windows(2).all(|w| w[1] == w[0] + 1) => format!("{lo} to {hi}"),
                _ => {
                    let list: Vec<String> = ok.iter().map(u16::to_string).collect();
                    let (last, rest) = list.split_last().expect("never empty");
                    format!("{} or {last}", rest.join(", "))
                }
            }
        )),
        _ => Ok(()),
    }
}

pub fn parse(json: &str) -> Result<Change, String> {
    // A change with nothing to set may come as its bare name: <change>deload</change>.
    match json
        .trim()
        .to_ascii_lowercase()
        .replace(['_', '-'], " ")
        .as_str()
    {
        "deload" => return Ok(Change::Deload),
        "new block" | "newblock" => return Ok(Change::NewBlock),
        _ => {}
    }
    let raw: Raw = serde_json::from_str(json.trim())
        .map_err(|_| "it isn't in the format the app reads".to_string())?;
    let kind = raw.change.to_ascii_lowercase().replace(['_', '-'], " ");
    let range = |lo: u16, hi: u16| (lo..=hi).collect::<Vec<u16>>();
    let tweak = || -> Result<Tweak, String> {
        check("weekly_sets", raw.weekly_sets, &range(10, 20))?;
        Ok(Tweak {
            days: raw.days,
            minutes: raw.minutes,
            goal: match raw.goal.as_deref().map(norm).as_deref() {
                None => None,
                Some("hypertrophy") => Some(Aim::BuildMuscle),
                Some(goal) => Some(
                    Aim::ALL
                        .into_iter()
                        .find(|a| goal == norm(a.key()) || goal == norm(a.name()))
                        .ok_or(
                            r#"goal must be "muscle", "strength", "lose weight" or "tone up""#,
                        )?,
                ),
            },
            weekly_sets: raw.weekly_sets,
            equipment: named(
                "equipment",
                &raw.equipment,
                &Equipment::ALL,
                Equipment::name,
            )?,
            focus: named("muscle", &raw.focus, &Muscle::ALL, Muscle::name)?,
            spare: named("joint", &raw.spare, &Joint::ALL, Joint::name)?,
            block_weeks: raw.block_weeks,
        })
    };
    match kind.trim() {
        "week" => {
            check("days", raw.days, &range(1, 6))?;
            check("minutes", raw.minutes, &range(30, 120))?;
            // A block's length is not a thing to change for one week.
            Ok(Change::Week(Tweak {
                block_weeks: None,
                ..tweak()?
            }))
        }
        "plan" => {
            check("days", raw.days, &range(2, 6))?;
            check("minutes", raw.minutes, &PLAN_MINUTES)?;
            let weeks: Vec<u16> = BLOCK_WEEKS.iter().map(|&w| u16::from(w)).collect();
            check("block_weeks", raw.block_weeks, &weeks)?;
            Ok(Change::Plan(tweak()?))
        }
        "swap" => {
            let from = find_exercise(raw.from.as_deref().unwrap_or_default())?.id;
            let to = match raw.to.as_deref() {
                Some(t) => Some(find_exercise(t)?.id),
                None => None,
            };
            Ok(Change::Swap { from, to })
        }
        "deload" => Ok(Change::Deload),
        "new block" | "newblock" => Ok(Change::NewBlock),
        other => Err(format!("it is an unknown kind of change, \"{other}\"")),
    }
}

/// Weekly hard sets for one muscle, before and after the change.
#[derive(Clone, Debug, PartialEq)]
pub struct SetsChange {
    pub muscle: Muscle,
    pub before: f32,
    pub after: f32,
    pub target: f32,
}

/// What a change would do, for the athlete to look at before applying it.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub title: &'static str,
    pub summary: String,
    pub before: Vec<Session>,
    pub after: Vec<Session>,
    /// Muscles whose weekly sets change.
    pub sets: Vec<SetsChange>,
    /// Applying would change something.
    pub changes: bool,
}

fn list<T: Copy>(items: &[T], name: fn(T) -> &'static str) -> String {
    items
        .iter()
        .map(|&i| name(i))
        .collect::<Vec<_>>()
        .join(", ")
}

fn same<T: PartialEq>(a: &[T], b: &[T]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.contains(x))
}

/// What differs between two sets of settings, in words.
fn differences(b: &Settings, a: &Settings) -> Vec<String> {
    let mut out = Vec::new();
    if a.days != b.days {
        out.push(format!("{} days a week instead of {}", a.days, b.days));
    }
    if a.session_minutes != b.session_minutes {
        out.push(format!(
            "{}-minute sessions instead of {}",
            a.session_minutes, b.session_minutes
        ));
    }
    if a.aim() != b.aim() {
        out.push(format!(
            "goal {} instead of {}",
            a.aim().phrase(),
            b.aim().phrase()
        ));
    }
    if a.weekly_sets != b.weekly_sets {
        out.push(format!(
            "{} sets per muscle a week instead of {}",
            a.weekly_sets, b.weekly_sets
        ));
    }
    if !same(&a.equipment, &b.equipment) {
        out.push(if a.equipment.is_empty() {
            "bodyweight only".to_string()
        } else {
            format!("equipment: {}", list(&a.equipment, Equipment::name))
        });
    }
    if !same(&a.focus, &b.focus) {
        out.push(if a.focus.is_empty() {
            "no focus muscles".to_string()
        } else {
            format!("focus: {}", list(&a.focus, Muscle::name))
        });
    }
    if !same(&a.spare, &b.spare) {
        out.push(if a.spare.is_empty() {
            "no joints spared".to_string()
        } else {
            format!("sparing: {}", list(&a.spare, Joint::name))
        });
    }
    if a.block_weeks != b.block_weeks {
        out.push(format!(
            "{}-week blocks instead of {}",
            a.block_weeks, b.block_weeks
        ));
    }
    out
}

fn sets_changes(
    before: &Volume,
    after: &Volume,
    target: impl Fn(Muscle) -> f32,
) -> Vec<SetsChange> {
    Muscle::ALL
        .iter()
        .map(|&m| SetsChange {
            muscle: m,
            before: sets(before, m),
            after: sets(after, m),
            target: target(m),
        })
        .filter(|c| fmt_sets(c.before) != fmt_sets(c.after))
        .collect()
}

fn add(a: &Volume, b: &Volume) -> Volume {
    let mut out = a.clone();
    for (m, n) in b {
        *out.entry(*m).or_default() += n;
    }
    out
}

impl AppData {
    pub(crate) fn done_this_week(&self, week: Week) -> usize {
        self.logs
            .iter()
            .filter(|w| w.started_ms >= week.start_ms)
            .count()
    }

    /// The plan's next sessions in rotation, as many as this week has left.
    fn usual_left(&self, plan: &Plan, week: Week) -> Vec<Session> {
        let n = plan.sessions.len();
        (0..n.saturating_sub(self.done_this_week(week)))
            .map(|i| plan.sessions[(self.next_session + i) % n].clone())
            .collect()
    }

    /// The sessions still to do this week: the changed week's, or the
    /// plan's next ones, as many as the week has left.
    pub fn left_this_week(&self, week: Week) -> Vec<Session> {
        if let Some(w) = self.week_plan_now(week.number) {
            return w.sessions.clone();
        }
        self.plan
            .as_ref()
            .map_or_else(Vec::new, |p| self.usual_left(p, week))
    }

    /// The rest of the week with `tweak`. The same number of sessions keeps
    /// the plan's own sessions; a different number makes new ones that fill
    /// in what this week still lacks.
    fn week_sessions(&self, tweak: &Tweak, week: Week) -> Vec<Session> {
        let settings = Tweak {
            days: None,
            ..tweak.clone()
        }
        .apply(&self.settings);
        let Some(plan) = &self.plan else {
            return Vec::new();
        };
        let usual = self.usual_left(plan, week).len();
        match tweak.days.filter(|&n| usize::from(n) != usual) {
            Some(n) => rest_of_week(&settings, n, &logged_volume(&self.logs, week.start_ms)),
            None => self.usual_left(&generate(&settings), week),
        }
    }

    /// Exercises that can stand in for `from`: the same movement, suiting
    /// the equipment and the joints to spare.
    pub(crate) fn swap_options(&self, from: &str) -> Vec<&'static Exercise> {
        alternatives(from, &self.settings.equipment)
            .into_iter()
            .filter(|e| self.settings.allows(e))
            .collect()
    }

    fn swap_target(
        &self,
        from: &'static str,
        to: Option<&'static str>,
    ) -> Result<&'static str, String> {
        let name = |id| exercise(id).map_or(id, |e| e.name);
        let in_plan = self
            .plan
            .iter()
            .flat_map(|p| &p.sessions)
            .flat_map(|s| &s.exercises)
            .any(|pe| pe.exercise_id == from);
        if !in_plan {
            return Err(format!("{} isn't in your plan", name(from)));
        }
        let fits: Vec<&'static str> = self.swap_options(from).into_iter().map(|e| e.id).collect();
        match to {
            Some(to) if fits.contains(&to) => Ok(to),
            Some(to) => Err(format!(
                "{} can't stand in for {} with your equipment and joints",
                name(to),
                name(from)
            )),
            None => fits.first().copied().ok_or_else(|| {
                format!(
                    "nothing else suits {} with your equipment and joints",
                    name(from)
                )
            }),
        }
    }

    /// What `change` would do now, or why it can't be made.
    pub fn preview(&self, change: &Change, week: Week) -> Result<Preview, String> {
        let plan = self.plan.as_ref();
        if plan.is_none() && !matches!(change, Change::Plan(_)) {
            return Err("there is no plan yet".into());
        }
        let done = logged_volume(&self.logs, week.start_ms);
        let target = |m| self.settings.target(m);
        let block = self.block(week.number);
        Ok(match change {
            Change::Week(tweak) => {
                let before = self.left_this_week(week);
                let after = self.week_sessions(tweak, week);
                let mut parts = Vec::new();
                if after.len() != before.len() {
                    let n = after.len();
                    parts.push(format!(
                        "{n} session{} instead of {}",
                        if n == 1 { "" } else { "s" },
                        before.len()
                    ));
                }
                let week_settings = Tweak {
                    days: None,
                    ..tweak.clone()
                }
                .apply(&self.settings);
                parts.extend(differences(&self.settings, &week_settings));
                let summary = if parts.is_empty() {
                    "The rest of this week goes back to your usual plan.".to_string()
                } else {
                    format!(
                        "For the rest of this week: {}. Your usual plan comes back next week.",
                        parts.join("; ")
                    )
                };
                Preview {
                    title: change.title(),
                    summary,
                    sets: sets_changes(
                        &add(&done, &plan_volume(&before)),
                        &add(&done, &plan_volume(&after)),
                        target,
                    ),
                    changes: after != before,
                    before,
                    after,
                }
            }
            Change::Plan(tweak) => {
                let settings = tweak.apply(&self.settings);
                let before = plan.map_or_else(Vec::new, |p| p.sessions.clone());
                let after = generate(&settings).sessions;
                let parts = differences(&self.settings, &settings);
                Preview {
                    title: change.title(),
                    summary: if parts.is_empty() {
                        "Your settings stay as they are.".to_string()
                    } else {
                        format!("From now on: {}.", parts.join("; "))
                    },
                    sets: sets_changes(&plan_volume(&before), &plan_volume(&after), |m| {
                        settings.target(m)
                    }),
                    changes: settings != self.settings || after != before,
                    before,
                    after,
                }
            }
            Change::Swap { from, to } => {
                let from: &'static str = from;
                let to = self.swap_target(from, *to)?;
                let mut after = self.clone_plan_only();
                after.swap_in_plan(from, to);
                let before = plan.map_or_else(Vec::new, |p| p.sessions.clone());
                let after = after.plan.map_or_else(Vec::new, |p| p.sessions);
                let name = |id| exercise(id).map_or(id, |e| e.name);
                Preview {
                    title: change.title(),
                    summary: format!(
                        "{} instead of {} in every session, and in plans made later.",
                        name(to),
                        name(from)
                    ),
                    sets: sets_changes(&plan_volume(&before), &plan_volume(&after), target),
                    changes: true,
                    before,
                    after,
                }
            }
            Change::Deload | Change::NewBlock => {
                let left = self.left_this_week(week);
                let light = |s: &Session| Session {
                    name: s.name.clone(),
                    exercises: s.exercises.iter().map(deload_dose).collect(),
                };
                let deload_now = block.is_some_and(|b| b.deload());
                let now: Vec<Session> = if deload_now {
                    left.iter().map(light).collect()
                } else {
                    left.clone()
                };
                let (after, summary, changes) = if *change == Change::Deload {
                    (
                        left.iter().map(light).collect(),
                        format!(
                            "This week becomes the deload week. {DELOAD_ADVICE} A new block starts next week."
                        ),
                        !deload_now,
                    )
                } else {
                    (
                        left.clone(),
                        format!(
                            "A new {}-week block starts this week{}.",
                            self.settings.block_weeks,
                            if deload_now {
                                ", so this week is a normal week, not a deload"
                            } else {
                                ""
                            }
                        ),
                        block.is_some_and(|b| b.week != 1),
                    )
                };
                Preview {
                    title: change.title(),
                    summary,
                    sets: sets_changes(
                        &add(&done, &plan_volume(&now)),
                        &add(&done, &plan_volume(&after)),
                        target,
                    ),
                    changes,
                    before: now,
                    after,
                }
            }
        })
    }

    /// Settings and plan only: enough to try a change on.
    fn clone_plan_only(&self) -> AppData {
        AppData {
            settings: self.settings.clone(),
            plan: self.plan.clone(),
            week_plan: self.week_plan.clone(),
            ..AppData::default()
        }
    }

    /// Makes `change`. Weights and reps still come from the rules.
    pub fn apply_change(&mut self, change: &Change, week: Week) -> Result<(), String> {
        self.preview(change, week)?;
        match change {
            Change::Week(tweak) => {
                let sessions = self.week_sessions(tweak, week);
                self.week_plan = Some(WeekPlan {
                    week: week.number,
                    sessions,
                });
            }
            Change::Plan(tweak) => {
                let settings = tweak.apply(&self.settings);
                let mut plan = generate(&settings);
                // The block carries on where it was.
                plan.start_week = self
                    .plan
                    .as_ref()
                    .map(|p| p.start_week)
                    .filter(|&w| w != 0)
                    .unwrap_or(week.number);
                if settings.days != self.settings.days {
                    self.next_session = 0;
                }
                self.next_session %= plan.sessions.len().max(1);
                self.settings = settings;
                self.plan = Some(plan);
            }
            Change::Swap { from, to } => {
                let to = self.swap_target(from, *to)?;
                self.swap_in_plan(from, to);
            }
            Change::Deload => self.deload_now(week.number),
            Change::NewBlock => self.new_block(week.number),
        }
        Ok(())
    }
}

/// What Undo puts back: the fields `apply_change` may change, as they were
/// before Apply, and a fingerprint of the state just after it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Undo {
    /// The coach message that proposed the change.
    pub id: String,
    pub settings: Settings,
    pub plan: Option<Plan>,
    pub next_session: usize,
    pub week_plan: Option<WeekPlan>,
    pub after: u64,
}

impl AppData {
    /// Applies the change proposed in message `id` and keeps what Undo needs.
    /// A change is applied once; a dismissed one can still be.
    pub fn apply_proposal(&mut self, id: &str, change: &Change, week: Week) -> Result<(), String> {
        if matches!(
            self.coach.decision(id),
            Decision::Applied | Decision::Undone
        ) {
            return Err("it was already applied".into());
        }
        let before = Undo {
            id: id.to_string(),
            settings: self.settings.clone(),
            plan: self.plan.clone(),
            next_session: self.next_session,
            week_plan: self.week_plan.clone(),
            after: 0,
        };
        self.apply_change(change, week)?;
        self.coach.mark_applied(id);
        self.undo = Some(Undo {
            after: self.fingerprint(),
            ..before
        });
        Ok(())
    }

    /// Undo stays possible until anything else changes: the settings, the
    /// plan, the rotation, the week's sessions or the workout in progress.
    pub fn can_undo(&self, id: &str) -> bool {
        self.coach.decision(id) == Decision::Applied
            && self
                .undo
                .as_ref()
                .is_some_and(|u| u.id == id && u.after == self.fingerprint())
    }

    /// Puts back the plan as it was before Apply. Undone is final.
    pub fn undo_proposal(&mut self, id: &str) -> Result<(), String> {
        if !self.can_undo(id) {
            return Err("it can no longer be undone".into());
        }
        if let Some(u) = self.undo.take() {
            self.settings = u.settings;
            self.plan = u.plan;
            self.next_session = u.next_session;
            self.week_plan = u.week_plan;
        }
        self.coach.mark_undone(id);
        Ok(())
    }

    /// FNV-1a over the state Undo watches; the same in every build, unlike
    /// the standard hasher. A backup time is left out, so a backup doesn't
    /// end Undo.
    fn fingerprint(&self) -> u64 {
        let json = serde_json::to_string(&(
            &self.settings,
            &self.plan,
            self.next_session,
            &self.active,
            &self.week_plan,
        ))
        .expect("app data always serialises");
        json.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::{ExerciseLog, SetLog, WorkoutLog};

    const DAY: i64 = 24 * 60 * 60 * 1000;
    const WEEK: Week = Week {
        number: 100,
        start_ms: 700 * DAY,
    };

    fn data() -> AppData {
        let settings = Settings::default();
        let mut plan = generate(&settings);
        plan.start_week = 98;
        AppData {
            settings,
            plan: Some(plan),
            ..AppData::default()
        }
    }

    /// Finishes the next session with every set done.
    fn train(d: &mut AppData, at_ms: i64) {
        let changed = d
            .week_plan_now(WEEK.number)
            .is_some_and(|w| !w.sessions.is_empty());
        let i = if changed { 0 } else { d.next_session };
        d.start_workout(i, at_ms, WEEK.number, None);
        for e in &mut d.active.as_mut().unwrap().exercises {
            for s in &mut e.sets {
                s.done = true;
                s.reps = 8;
            }
        }
        d.finish_workout(at_ms + 3_600_000);
    }

    #[test]
    fn the_change_line_is_hidden_even_while_it_streams_in() {
        let reply =
            "Two full-body days cover it.\n<change>{\"change\":\"week\",\"days\":2}</change>";
        assert_eq!(visible(reply), "Two full-body days cover it.");
        assert_eq!(visible("Two days.\n<cha"), "Two days.");
        assert_eq!(visible("Two days.\n<change>{\"change\":"), "Two days.");
        assert_eq!(
            visible("Swap it.\n```\n<change>{}</change>\n```"),
            "Swap it."
        );
        assert_eq!(visible("No change. 3 < 4"), "No change. 3 < 4");
        assert_eq!(
            proposed(reply),
            Some(Ok(Change::Week(Tweak {
                days: Some(2),
                ..Tweak::default()
            })))
        );
        assert_eq!(proposed("Nothing to change."), None);
        assert_eq!(
            proposed("x <change>{\"change\":\"week\""),
            Some(Err("it was cut off".into()))
        );
    }

    #[test]
    fn the_examples_in_the_coach_rules_all_parse() {
        // Copied from SYSTEM in worker/src/index.js.
        for json in [
            r#"{"change":"week","days":2,"minutes":45,"equipment":["Dumbbells","Bench"],"spare":["Knees"]}"#,
            r#"{"change":"plan","days":3,"minutes":60,"goal":"muscle","weekly_sets":12,"equipment":["Barbell","Dumbbells"],"focus":["Chest"],"spare":["Knees"],"block_weeks":6}"#,
            r#"{"change":"swap","from":"Back Squat","to":"Leg Press"}"#,
            r#"{"change":"deload"}"#,
            r#"{"change":"new block"}"#,
        ] {
            assert!(parse(json).is_ok(), "{json}: {:?}", parse(json));
        }
    }

    #[test]
    fn names_are_read_loosely_and_bad_values_explained() {
        let p = |json: &str| parse(json);
        assert_eq!(
            p(
                r#"{"change":"plan","equipment":["dumbbell","Pull up bar"],"spare":["lower back"],"focus":["Chest"],"goal":"strength"}"#
            ),
            Ok(Change::Plan(Tweak {
                equipment: Some(vec![Equipment::Dumbbell, Equipment::PullUpBar]),
                spare: Some(vec![Joint::LowerBack]),
                focus: Some(vec![Muscle::Chest]),
                goal: Some(Aim::GetStronger),
                ..Tweak::default()
            }))
        );
        assert_eq!(
            p(r#"{"change":"swap","from":"Back Squat","to":"leg-press"}"#),
            Ok(Change::Swap {
                from: "back-squat",
                to: Some("leg-press")
            })
        );
        assert_eq!(p(r#"{"change":"new block"}"#), Ok(Change::NewBlock));
        assert_eq!(p(r#"{"change":"Deload"}"#), Ok(Change::Deload));
        let err = |json: &str| p(json).unwrap_err();
        assert_eq!(err(r#"{"change":"plan","days":7}"#), "days must be 2 to 6");
        assert_eq!(
            err(r#"{"change":"plan","minutes":50}"#),
            "minutes must be 45, 60, 75 or 90"
        );
        assert_eq!(err(r#"{"change":"week","days":0}"#), "days must be 1 to 6");
        assert_eq!(
            err(r#"{"change":"week","equipment":["Kettlebell"]}"#),
            "it names an unknown equipment, \"Kettlebell\""
        );
        assert_eq!(
            err(r#"{"change":"swap","from":"Moon Squat"}"#),
            "it names an unknown exercise, \"Moon Squat\""
        );
        assert_eq!(
            err(r#"{"change":"holiday"}"#),
            "it is an unknown kind of change, \"holiday\""
        );
        assert_eq!(err("days: 2"), "it isn't in the format the app reads");
    }

    #[test]
    fn a_change_with_nothing_to_set_may_come_as_its_bare_name() {
        // Every deload the model proposed on 9 Dec 2026 came like this (6 of 6).
        assert_eq!(
            proposed("\n\n<change>deload</change>"),
            Some(Ok(Change::Deload))
        );
        assert_eq!(parse(" New-Block "), Ok(Change::NewBlock));
        // A bare week or plan change would change nothing, so it stays unreadable.
        for bare in ["week", "plan", "swap"] {
            assert_eq!(
                parse(bare),
                Err("it isn't in the format the app reads".into()),
                "{bare}"
            );
        }
    }

    #[test]
    fn fewer_days_this_week_fill_in_what_the_week_still_lacks() {
        let mut d = data();
        // Upper A done on Monday: three sessions left of four.
        train(&mut d, WEEK.start_ms + DAY);
        assert_eq!(d.left_this_week(WEEK).len(), 3);
        let one_day = Change::Week(Tweak {
            days: Some(1),
            ..Tweak::default()
        });
        let p = d.preview(&one_day, WEEK).unwrap();
        assert_eq!(p.title, "Change this week");
        assert_eq!(
            p.summary,
            "For the rest of this week: 1 session instead of 3. Your usual plan comes back next week."
        );
        assert_eq!(p.after.len(), 1);
        assert_eq!(p.after[0].name, "Full Body");
        assert!(p.changes);
        // The upper body is already trained, so the one session leans on legs.
        let v = plan_volume(&p.after);
        assert!(sets(&v, Muscle::Quads) > sets(&v, Muscle::Chest));

        d.apply_change(&one_day, WEEK).unwrap();
        assert_eq!(d.sessions_now(WEEK.number)[0].name, "Full Body");
        let rotation = d.next_session;
        train(&mut d, WEEK.start_ms + 3 * DAY);
        // Crossed off the week; the plan's rotation waits for next week.
        let w = d.week_plan_now(WEEK.number).unwrap();
        assert!(w.sessions.is_empty());
        assert_eq!(d.next_session, rotation);
        assert_eq!(
            d.sessions_now(WEEK.number),
            &d.plan.as_ref().unwrap().sessions[..]
        );
        // Next week the usual plan is back.
        assert!(d.week_plan_now(WEEK.number + 1).is_none());
        d.start_workout(0, WEEK.start_ms + 8 * DAY, WEEK.number + 1, None);
        assert!(d.week_plan.is_none());
        assert_eq!(
            d.active.as_ref().unwrap().session_name,
            d.plan.as_ref().unwrap().sessions[0].name
        );
    }

    #[test]
    fn other_equipment_this_week_keeps_the_usual_sessions() {
        let d = data();
        let hotel = Change::Week(Tweak {
            equipment: Some(vec![Equipment::Dumbbell, Equipment::Bench]),
            // As many sessions as the week has left: the same sessions.
            days: Some(4),
            ..Tweak::default()
        });
        let p = d.preview(&hotel, WEEK).unwrap();
        assert_eq!(
            p.summary,
            "For the rest of this week: equipment: Dumbbells, Bench. Your usual plan comes back next week."
        );
        let names = |s: &[Session]| s.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&p.after), names(&p.before));
        for pe in p.after.iter().flat_map(|s| &s.exercises) {
            let ex = exercise(&pe.exercise_id).unwrap();
            assert!(
                ex.equipment
                    .iter()
                    .all(|q| [Equipment::Dumbbell, Equipment::Bench].contains(q)),
                "{}",
                ex.id
            );
        }
        // The settings themselves stay.
        let mut applied = d.clone();
        applied.apply_change(&hotel, WEEK).unwrap();
        assert_eq!(applied.settings, d.settings);
        // Once applied, the same change has nothing left to do.
        assert!(!applied.preview(&hotel, WEEK).unwrap().changes);
    }

    #[test]
    fn a_plan_change_keeps_the_block_and_says_what_changed() {
        let mut d = data();
        d.next_session = 3;
        let change = parse(r#"{"change":"plan","days":3,"minutes":75}"#).unwrap();
        let p = d.preview(&change, WEEK).unwrap();
        assert_eq!(
            p.summary,
            "From now on: 3 days a week instead of 4; 75-minute sessions instead of 60."
        );
        assert_eq!(p.before.len(), 4);
        assert_eq!(p.after.len(), 3);
        d.apply_change(&change, WEEK).unwrap();
        assert_eq!(d.settings.days, 3);
        assert_eq!(d.plan.as_ref().unwrap().start_week, 98);
        assert_eq!(d.next_session, 0);
        assert!(!d.preview(&change, WEEK).unwrap().changes);
    }

    #[test]
    fn a_swap_must_suit_the_movement_equipment_and_joints() {
        let mut d = data();
        let to_press = parse(r#"{"change":"swap","from":"Back Squat","to":"Leg Press"}"#).unwrap();
        let p = d.preview(&to_press, WEEK).unwrap();
        assert_eq!(
            p.summary,
            "Leg Press instead of Back Squat in every session, and in plans made later."
        );
        let bad = parse(r#"{"change":"swap","from":"Back Squat","to":"Bench Press"}"#).unwrap();
        assert_eq!(
            d.preview(&bad, WEEK).unwrap_err(),
            "Bench Press can't stand in for Back Squat with your equipment and joints"
        );
        let ids = |d: &AppData| -> Vec<String> {
            d.plan
                .iter()
                .flat_map(|p| &p.sessions)
                .flat_map(|s| &s.exercises)
                .map(|pe| pe.exercise_id.clone())
                .collect()
        };
        let outside = crate::catalog::CATALOG
            .iter()
            .find(|e| !ids(&d).iter().any(|id| id == e.id))
            .unwrap();
        let absent = Change::Swap {
            from: outside.id,
            to: None,
        };
        assert_eq!(
            d.preview(&absent, WEEK).unwrap_err(),
            format!("{} isn't in your plan", outside.name)
        );
        d.apply_change(&to_press, WEEK).unwrap();
        assert!(!ids(&d).iter().any(|id| id == "back-squat"));
        assert_eq!(
            d.settings.swaps.get("back-squat").map(String::as_str),
            Some("leg-press")
        );
    }

    #[test]
    fn deload_and_new_block_move_the_block_and_show_the_lighter_week() {
        let mut d = data();
        let p = d.preview(&Change::Deload, WEEK).unwrap();
        assert!(p.changes);
        assert_eq!(
            p.before[0].exercises[0].sets,
            d.plan.as_ref().unwrap().sessions[0].exercises[0].sets
        );
        assert_eq!(
            p.after[0].exercises[0].sets,
            p.before[0].exercises[0].sets.div_ceil(2)
        );
        assert!(p.sets.iter().all(|c| c.after < c.before));
        d.apply_change(&Change::Deload, WEEK).unwrap();
        assert!(d.block(WEEK.number).unwrap().deload());
        assert!(!d.preview(&Change::Deload, WEEK).unwrap().changes);
        let fresh = d.preview(&Change::NewBlock, WEEK).unwrap();
        assert!(
            fresh
                .summary
                .ends_with("so this week is a normal week, not a deload.")
        );
        d.apply_change(&Change::NewBlock, WEEK).unwrap();
        assert_eq!(d.block(WEEK.number).unwrap().week, 1);
        assert!(!d.preview(&Change::NewBlock, WEEK).unwrap().changes);
    }

    #[test]
    fn nothing_but_a_plan_change_works_without_a_plan() {
        let mut d = AppData::default();
        assert_eq!(
            d.preview(&Change::Deload, WEEK).unwrap_err(),
            "there is no plan yet"
        );
        d.apply_change(&parse(r#"{"change":"plan","days":3}"#).unwrap(), WEEK)
            .unwrap();
        assert_eq!(d.plan.as_ref().unwrap().sessions.len(), 3);
        assert_eq!(d.plan.as_ref().unwrap().start_week, WEEK.number);
    }

    #[test]
    fn sessions_already_logged_before_the_week_count_nothing() {
        let mut d = data();
        d.logs.push(WorkoutLog {
            started_ms: WEEK.start_ms - DAY,
            session_index: 0,
            session_name: "Upper A".into(),
            exercises: vec![ExerciseLog {
                planned: d.plan.as_ref().unwrap().sessions[0].exercises[0].clone(),
                sets: vec![SetLog {
                    done: true,
                    reps: 8,
                    ..SetLog::default()
                }],
                note: String::new(),
                swapped_from: None,
            }],
            readiness: None,
            deload: false,
            edited_ms: 0,
            warmed_up: false,
            ended_ms: 0,
        });
        assert_eq!(d.left_this_week(WEEK).len(), 4);
    }

    #[test]
    fn the_coach_can_set_every_goal_and_undo_it() {
        for aim in Aim::ALL {
            let json = format!(r#"{{"change":"plan","goal":"{}"}}"#, aim.key());
            let change = parse(&json).unwrap();
            let want = Tweak {
                goal: Some(aim),
                ..Tweak::default()
            };
            assert_eq!(change, Change::Plan(want));
            assert_eq!(parse(&change.to_json()), Ok(change));
        }
        assert_eq!(
            parse(r#"{"change":"plan","goal":"diet"}"#).unwrap_err(),
            r#"goal must be "muscle", "strength", "lose weight" or "tone up""#
        );

        let mut d = data();
        let change = parse(r#"{"change":"plan","goal":"lose weight"}"#).unwrap();
        let p = d.preview(&change, WEEK).unwrap();
        assert!(p.changes);
        assert!(
            p.summary
                .contains("goal lose weight instead of build muscle"),
            "{}",
            p.summary
        );
        assert!(p.sets.is_empty(), "the training stays the same");
        d.apply_proposal("m", &change, WEEK).unwrap();
        assert_eq!(d.settings.aim(), Aim::LoseWeight);
        d.undo_proposal("m").unwrap();
        assert_eq!(d.settings.aim(), Aim::BuildMuscle);
    }

    /// Every kind of change, with every field `parse` reads.
    fn every_change() -> Vec<Change> {
        let full = Tweak {
            days: Some(3),
            minutes: Some(45),
            goal: Some(Aim::GetStronger),
            weekly_sets: Some(12),
            equipment: Some(Equipment::ALL.to_vec()),
            focus: Some(Muscle::ALL.to_vec()),
            spare: Some(Joint::ALL.to_vec()),
            block_weeks: None,
        };
        vec![
            Change::Week(full.clone()),
            Change::Week(Tweak::default()),
            Change::Week(Tweak {
                days: Some(1),
                equipment: Some(vec![]),
                focus: Some(vec![]),
                spare: Some(vec![]),
                ..Tweak::default()
            }),
            Change::Plan(Tweak {
                goal: Some(Aim::BuildMuscle),
                block_weeks: Some(6),
                ..full
            }),
            Change::Plan(Tweak::default()),
            Change::Swap {
                from: "back-squat",
                to: Some("leg-press"),
            },
            Change::Swap {
                from: "back-squat",
                to: None,
            },
            Change::Deload,
            Change::NewBlock,
        ]
    }

    #[test]
    fn to_json_reads_back_as_the_same_change() {
        for c in every_change() {
            let json = c.to_json();
            assert_eq!(parse(&json), Ok(c.clone()), "{json}");
            // As the app stores it: the reply, then the change on its own line.
            let stored = format!("Have a look.\n<change>{json}</change>");
            assert_eq!(proposed(&stored), Some(Ok(c)), "{stored}");
        }
    }

    #[test]
    fn to_json_names_every_exercise_so_that_it_reads_back() {
        for e in crate::catalog::CATALOG {
            let c = Change::Swap {
                from: e.id,
                to: Some(e.id),
            };
            assert_eq!(parse(&c.to_json()), Ok(c.clone()), "{}", e.name);
        }
    }

    #[test]
    fn describe_says_what_a_change_does_without_the_athletes_data() {
        let week = |t: Tweak| Change::Week(t);
        let none = Tweak::default();
        let cases = [
            (
                week(Tweak {
                    days: Some(2),
                    ..Tweak::default()
                }),
                "this week: 2 more sessions",
            ),
            (
                week(Tweak {
                    days: Some(1),
                    minutes: Some(45),
                    equipment: Some(vec![Equipment::Dumbbell, Equipment::Bench]),
                    spare: Some(vec![Joint::Knees]),
                    ..Tweak::default()
                }),
                "this week: 1 more session; 45-minute sessions; equipment: Dumbbells, Bench; sparing: Knees",
            ),
            (week(none.clone()), "this week as planned"),
            (
                Change::Plan(Tweak {
                    days: Some(3),
                    goal: Some(Aim::GetStronger),
                    weekly_sets: Some(12),
                    equipment: Some(vec![]),
                    focus: Some(vec![Muscle::Chest]),
                    spare: Some(vec![]),
                    block_weeks: Some(5),
                    ..Tweak::default()
                }),
                "the plan: 3 days a week; goal get stronger; 12 sets per muscle a week; bodyweight only; focus: Chest; no joints spared; 5-week blocks",
            ),
            (Change::Plan(none), "the plan as it is"),
            (
                Change::Swap {
                    from: "back-squat",
                    to: Some("leg-press"),
                },
                "swap Back Squat for Leg Press",
            ),
            (
                Change::Swap {
                    from: "back-squat",
                    to: None,
                },
                "swap Back Squat for an alternative",
            ),
            (Change::Deload, "a deload this week"),
            (Change::NewBlock, "a new block"),
        ];
        for (c, words) in cases {
            assert_eq!(c.describe(), words);
        }
    }

    /// The fields Apply may change.
    fn applied_state(d: &AppData) -> (Settings, Option<Plan>, usize, Option<WeekPlan>) {
        (
            d.settings.clone(),
            d.plan.clone(),
            d.next_session,
            d.week_plan.clone(),
        )
    }

    #[test]
    fn undo_puts_back_what_apply_changed() {
        let hotel = parse(r#"{"change":"week","days":2,"equipment":["Dumbbells","Bench"]}"#);
        let plan = parse(r#"{"change":"plan","days":3,"minutes":75}"#);
        let swap = parse(r#"{"change":"swap","from":"Back Squat","to":"Leg Press"}"#);
        for change in [
            hotel.unwrap(),
            plan.unwrap(),
            swap.unwrap(),
            Change::Deload,
            Change::NewBlock,
        ] {
            let mut d = data();
            d.next_session = 1;
            let before = applied_state(&d);
            assert!(!d.can_undo("m"));
            d.apply_proposal("m", &change, WEEK).unwrap();
            assert_ne!(applied_state(&d), before, "{change:?} changed nothing");
            assert!(d.can_undo("m"), "{change:?}");
            d.undo_proposal("m").unwrap();
            assert_eq!(applied_state(&d), before, "{change:?}");
            assert_eq!(d.coach.decision("m"), crate::memory::Decision::Undone);
            assert!(!d.can_undo("m"));
            assert!(d.undo_proposal("m").is_err());
            // Undone is final: ask the coach again instead.
            assert!(d.apply_proposal("m", &change, WEEK).is_err());
        }
    }

    #[test]
    fn undo_ends_once_anything_else_changes() {
        let days = |n: u8| {
            Change::Week(Tweak {
                days: Some(n),
                ..Tweak::default()
            })
        };
        let applied = || {
            let mut d = data();
            d.apply_proposal("m", &days(2), WEEK).unwrap();
            d
        };
        let mut d = applied();
        d.settings.weekly_sets += 1;
        assert!(!d.can_undo("m"), "a settings edit");
        let mut d = applied();
        d.start_workout(0, WEEK.start_ms + DAY, WEEK.number, None);
        assert!(!d.can_undo("m"), "a workout started");
        let mut d = applied();
        train(&mut d, WEEK.start_ms + DAY);
        assert!(!d.can_undo("m"), "a workout logged");
        // A backup is not a change to the plan.
        let mut d = applied();
        d.last_backup_ms = Some(WEEK.start_ms);
        assert!(d.can_undo("m"));
        // Only the newest Apply can be undone.
        d.apply_proposal("n", &days(3), WEEK).unwrap();
        assert!(!d.can_undo("m") && d.can_undo("n"));
        // Undo survives a reload.
        let json = serde_json::to_string(&d).unwrap();
        let back: AppData = serde_json::from_str(&json).unwrap();
        assert!(back.can_undo("n"));
    }

    #[test]
    fn a_change_is_applied_once_and_a_dismissed_one_still_can_be() {
        let mut d = data();
        let change = Change::Deload;
        d.coach.mark_dismissed("m");
        d.apply_proposal("m", &change, WEEK).unwrap();
        assert_eq!(d.coach.decision("m"), crate::memory::Decision::Applied);
        assert!(d.apply_proposal("m", &change, WEEK).is_err());
        // A change that can't be made leaves no Undo behind.
        let mut d = data();
        let gone = Change::Swap {
            from: "leg-press",
            to: Some("back-squat"),
        };
        if d.apply_proposal("x", &gone, WEEK).is_err() {
            assert!(d.undo.is_none() && d.coach.decision("x") == crate::memory::Decision::Waiting);
        }
    }
}
