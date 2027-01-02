//! Program generator. Turns a few settings into a weekly plan that meets the
//! evidence-based targets for frequency, volume, effort and rest:
//!
//! - Each muscle trained at least twice a week (ACSM 2026 position stand).
//! - 10-20 hard sets per muscle per week. Gains flatten past roughly 12-20
//!   (Pelland et al. dose-response meta-regression).
//! - Sets end 0-3 reps short of failure. Failure is not required (Refalo 2023).
//! - Strength: heavy main lifts (about 80%+ of 1RM) for 2-3 sets (ACSM 2026).
//! - Rest at least 90 s. No clear extra growth beyond that (Singer 2024).
//!
//! The athlete can also pick focus muscles (a higher target), joints to spare
//! (exercises that load them most are left out) and exercises swapped for good.

use crate::aim::Track;
use crate::block::DEFAULT_BLOCK_WEEKS;
use crate::catalog::{CATALOG, Equipment, Exercise, Joint, Muscle, Pattern, exercise, strains};
use crate::standards::Sex;
use crate::units::Units;
use crate::volume::{Volume, fmt_sets, plan_frequency, plan_volume, sets};
use crate::warmup;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

/// Extra weekly sets for a focus muscle, within the 20-set ceiling.
pub const FOCUS_EXTRA: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Goal {
    Hypertrophy,
    Strength,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub goal: Goal,
    /// Training days per week, 2 to 6.
    pub days: u8,
    /// Longest session wanted, in minutes.
    pub session_minutes: u16,
    /// Weekly hard-set target per muscle, 10 to 20.
    pub weekly_sets: u8,
    pub equipment: Vec<Equipment>,
    /// Muscles to bring up: their weekly target is higher.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub focus: Vec<Muscle>,
    /// Joints to spare: the exercises that load them most are left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spare: Vec<Joint>,
    /// Exercises swapped for good: plans use the value instead of the key.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub swaps: BTreeMap<String, String>,
    /// How the week is divided into sessions.
    #[serde(default, skip_serializing_if = "is_auto")]
    pub split: Split,
    /// Weeks in a training block, the deload week included.
    #[serde(
        default = "default_block_weeks",
        skip_serializing_if = "is_default_block"
    )]
    pub block_weeks: u8,
    /// For a first guess at the weight on a new exercise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sex: Option<Sex>,
    /// Year of birth, so the age stays right as years pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub born: Option<u16>,
    /// In centimetres. Only to tell when someone is already light.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_cm: Option<f32>,
    /// Kilograms or pounds. Only how weights are planned and shown:
    /// everything stored stays in kilograms and centimetres.
    #[serde(default, skip_serializing_if = "is_metric")]
    pub units: Units,
    /// Set by the goals that train like `Hypertrophy` but follow something else
    /// on Progress. `Settings::aim` reads it together with `goal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<Track>,
}

fn default_block_weeks() -> u8 {
    DEFAULT_BLOCK_WEEKS
}

fn is_default_block(weeks: &u8) -> bool {
    *weeks == DEFAULT_BLOCK_WEEKS
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

fn is_metric(units: &Units) -> bool {
    *units == Units::Metric
}

fn is_auto(split: &Split) -> bool {
    *split == Split::Auto
}

/// How the week is divided into sessions. Split and full-body training build
/// about the same muscle for the same weekly sets; training a muscle twice a
/// week has a small edge over once (Schoenfeld, Ogborn and Krieger 2016), so
/// plans warn when a muscle gets one day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Split {
    /// Picked from the days a week.
    #[default]
    Auto,
    FullBody,
    UpperLower,
    PushPullLegs,
    /// Push, pull and legs, then upper and lower (PPLUL).
    PushPullLegsUpperLower,
    /// Chest and back, shoulders and arms, legs.
    Arnold,
    /// One day each for chest, back, shoulders, arms and legs ("bro split").
    BodyPart,
    /// Power Hypertrophy Upper Lower.
    Phul,
    /// Power Hypertrophy Adaptive Training.
    Phat,
}

impl Split {
    pub const ALL: [Split; 9] = [
        Split::Auto,
        Split::FullBody,
        Split::UpperLower,
        Split::PushPullLegs,
        Split::PushPullLegsUpperLower,
        Split::Arnold,
        Split::BodyPart,
        Split::Phul,
        Split::Phat,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Split::Auto => "Auto",
            Split::FullBody => "Full body",
            Split::UpperLower => "Upper/lower",
            Split::PushPullLegs => "Push/pull/legs",
            Split::PushPullLegsUpperLower => "Push/pull/legs + upper/lower",
            Split::Arnold => "Arnold split",
            Split::BodyPart => "Body part split",
            Split::Phul => "PHUL",
            Split::Phat => "PHAT",
        }
    }

    /// What the days train, for the setup form.
    pub fn about(self) -> &'static str {
        match self {
            Split::Auto => {
                "Picked from your days: full body for 2 or 3, upper/lower for 4, push/pull/legs with upper/lower for 5, push/pull/legs twice for 6."
            }
            Split::FullBody => "Every session trains the whole body.",
            Split::UpperLower => "Upper body one day, legs the next.",
            Split::PushPullLegs => {
                "Push: chest, shoulders, triceps. Pull: back, biceps. Legs. With fewer than 6 days, some muscles get one day a week."
            }
            Split::PushPullLegsUpperLower => {
                "Push, pull and legs, then upper and lower: every muscle twice in 5 days."
            }
            Split::Arnold => {
                "Chest and back, shoulders and arms, legs. With fewer than 6 days, some muscles get one day a week."
            }
            Split::BodyPart => {
                "One day each for chest, back, shoulders, arms and legs: every muscle once a week."
            }
            Split::Phul => {
                "A heavy upper and lower day for strength, then an upper and lower day with more reps for size."
            }
            Split::Phat => {
                "A heavy upper and lower day for strength, then back and shoulders, legs, and chest and arms for size."
            }
        }
    }

    /// Training days a week the split is laid out for.
    pub fn days(self) -> RangeInclusive<u8> {
        match self {
            Split::Auto | Split::FullBody | Split::UpperLower => 2..=6,
            Split::PushPullLegs | Split::Arnold => 3..=6,
            Split::Phul => 4..=4,
            Split::PushPullLegsUpperLower | Split::BodyPart | Split::Phat => 5..=5,
        }
    }

    pub fn fits(self, days: u8) -> bool {
        self.days().contains(&days)
    }

    /// The closest day count the split is laid out for.
    pub fn nearest_days(self, days: u8) -> u8 {
        days.clamp(*self.days().start(), *self.days().end())
    }

    /// The sessions of a week, and a warning when the split doesn't fit the days.
    fn layout(self, days: u8) -> (Vec<Day>, Option<String>) {
        use Day::*;
        if self == Split::Auto {
            return (auto(days), None);
        }
        if !self.fits(days) {
            let (lo, hi) = (*self.days().start(), *self.days().end());
            let range = if lo == hi {
                format!("{lo} days")
            } else {
                format!("{lo} to {hi} days")
            };
            let warning = format!(
                "{} needs {range} a week, so this plan uses the usual split for {}.",
                self.name(),
                days.clamp(2, 6)
            );
            return (auto(days), Some(warning));
        }
        let cycle = |days_in_turn: &[Day]| -> Vec<Day> {
            days_in_turn
                .iter()
                .copied()
                .cycle()
                .take(usize::from(days))
                .collect()
        };
        let layout = match self {
            Split::Auto => auto(days),
            Split::FullBody => cycle(&[FullBody]),
            Split::UpperLower => cycle(&[Upper, Lower]),
            Split::PushPullLegs => cycle(&[Push, Pull, Legs]),
            Split::PushPullLegsUpperLower => vec![Push, Pull, Legs, Upper, Lower],
            Split::Arnold => cycle(&[ChestBack, ShouldersArms, Legs]),
            Split::BodyPart => vec![Chest, Back, Shoulders, Arms, Legs],
            Split::Phul => vec![UpperPower, LowerPower, UpperHypertrophy, LowerHypertrophy],
            Split::Phat => vec![
                UpperPower,
                LowerPower,
                BackShoulders,
                LowerHypertrophy,
                ChestArms,
            ],
        };
        (layout, None)
    }
}

impl Settings {
    /// Weekly hard-set target for `m`: focus muscles aim higher, up to 20.
    pub fn target(&self, m: Muscle) -> f32 {
        let base = self.weekly_sets.clamp(10, 20);
        if self.focus.contains(&m) {
            f32::from((base + FOCUS_EXTRA).min(20))
        } else {
            f32::from(base)
        }
    }

    /// Doable with the equipment, and easy on the joints being spared.
    pub fn allows(&self, e: &Exercise) -> bool {
        e.equipment.iter().all(|q| self.equipment.contains(q))
            && !strains(e.id).iter().any(|j| self.spare.contains(j))
    }

    /// Remembers that `from` is swapped for `to` for good. An earlier swap
    /// that led to `from` now leads to `to`.
    pub fn record_swap(&mut self, from: &str, to: &str) {
        for v in self.swaps.values_mut() {
            if v == from {
                *v = to.to_string();
            }
        }
        self.swaps.insert(from.to_string(), to.to_string());
        self.swaps.retain(|k, v| k != v);
    }

    /// `ex`, or what it was swapped for, if that is still allowed.
    fn swapped(&self, ex: &'static Exercise) -> &'static Exercise {
        self.swaps
            .get(ex.id)
            .and_then(|to| exercise(to))
            .filter(|to| self.allows(to))
            .unwrap_or(ex)
    }
}

impl Default for Settings {
    fn default() -> Self {
        // Upper/lower at 60 min meets every target with a full gym.
        Self {
            goal: Goal::Hypertrophy,
            days: 4,
            session_minutes: 60,
            weekly_sets: 10,
            equipment: Equipment::ALL.to_vec(),
            focus: Vec::new(),
            spare: Vec::new(),
            swaps: BTreeMap::new(),
            split: Split::Auto,
            block_weeks: DEFAULT_BLOCK_WEEKS,
            sex: None,
            born: None,
            height_cm: None,
            units: Units::Metric,
            track: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlannedExercise {
    pub exercise_id: String,
    pub sets: u8,
    pub rep_min: u8,
    pub rep_max: u8,
    pub rir_min: u8,
    pub rir_max: u8,
    pub rest_s: u16,
}

/// Seconds a set takes under load. Rest comes on top.
pub const WORK_SECONDS: u32 = 45;

impl PlannedExercise {
    fn set_seconds(&self) -> u32 {
        WORK_SECONDS + u32::from(self.rest_s)
    }

    pub fn seconds(&self) -> u32 {
        u32::from(self.sets) * self.set_seconds()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub name: String,
    pub exercises: Vec<PlannedExercise>,
}

impl Session {
    pub fn seconds(&self) -> u32 {
        self.exercises.iter().map(PlannedExercise::seconds).sum()
    }

    pub fn minutes(&self) -> u32 {
        self.seconds().div_ceil(60)
    }

    /// About how long the general warm-up before the session takes. Not in
    /// `minutes`, which is the lifting that the session length allows for.
    pub fn warm_up_minutes(&self) -> u32 {
        warmup::minutes(&warmup::warm_up(
            self.exercises.iter().map(|e| e.exercise_id.as_str()),
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub sessions: Vec<Session>,
    /// Targets the plan could not meet with the given days, time and equipment.
    pub warnings: Vec<String>,
    /// Week number (Mondays since 1970) the first training block began.
    /// 0 for a plan made before blocks existed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub start_week: i64,
}

/// "1:30" style.
pub fn fmt_rest(seconds: u16) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

struct Prescription {
    min_sets: u8,
    max_sets: u8,
    reps: (u8, u8),
    rir: (u8, u8),
    rest_s: u16,
}

fn prescription(goal: Goal, ex: &Exercise) -> Prescription {
    if goal == Goal::Strength && ex.main_lift {
        // 3-6 reps with 1-3 in reserve is roughly 80-90% of 1RM.
        Prescription {
            min_sets: 3,
            max_sets: 3,
            reps: (3, 6),
            rir: (1, 3),
            rest_s: 180,
        }
    } else if ex.compound {
        Prescription {
            min_sets: 2,
            max_sets: 5,
            reps: (6, 10),
            rir: (1, 3),
            rest_s: 120,
        }
    } else {
        Prescription {
            min_sets: 2,
            max_sets: 5,
            reps: (10, 15),
            rir: (0, 2),
            rest_s: 90,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Day {
    FullBody,
    Upper,
    Lower,
    Push,
    Pull,
    Legs,
    ChestBack,
    ShouldersArms,
    Chest,
    Back,
    Shoulders,
    Arms,
    /// PHUL and PHAT: heavy days, dosed for strength whatever the goal.
    UpperPower,
    LowerPower,
    /// PHUL and PHAT: the upper or lower day for size, with other exercises.
    UpperHypertrophy,
    LowerHypertrophy,
    BackShoulders,
    ChestArms,
}

impl Day {
    fn name(self) -> &'static str {
        match self {
            Day::FullBody => "Full Body",
            Day::Upper => "Upper",
            Day::Lower => "Lower",
            Day::Push => "Push",
            Day::Pull => "Pull",
            Day::Legs => "Legs",
            Day::ChestBack => "Chest & Back",
            Day::ShouldersArms => "Shoulders & Arms",
            Day::Chest => "Chest",
            Day::Back => "Back",
            Day::Shoulders => "Shoulders",
            Day::Arms => "Arms",
            Day::UpperPower => "Upper Power",
            Day::LowerPower => "Lower Power",
            Day::UpperHypertrophy => "Upper Hypertrophy",
            Day::LowerHypertrophy => "Lower Hypertrophy",
            Day::BackShoulders => "Back & Shoulders",
            Day::ChestArms => "Chest & Arms",
        }
    }

    fn power(self) -> bool {
        matches!(self, Day::UpperPower | Day::LowerPower)
    }

    /// Shifts the exercise choice, so a hypertrophy day doesn't repeat its
    /// power day's lifts.
    fn offset(self) -> usize {
        usize::from(matches!(
            self,
            Day::UpperHypertrophy | Day::LowerHypertrophy
        ))
    }

    /// Movement slots in priority order. When time is short the last ones go
    /// first. A pattern can come twice; the second takes another exercise.
    fn slots(self, variant: usize) -> Vec<Pattern> {
        use Pattern as P;
        let alt = variant % 2 == 1;
        match self {
            Day::UpperPower | Day::UpperHypertrophy => Day::Upper.slots(variant),
            Day::LowerPower | Day::LowerHypertrophy => Day::Lower.slots(variant),
            Day::ChestBack => vec![
                P::HorizontalPush,
                P::VerticalPull,
                P::HorizontalPull,
                P::ChestFly,
            ],
            Day::ShouldersArms => vec![
                P::VerticalPush,
                P::LateralRaise,
                P::TricepsExtension,
                P::Curl,
                P::RearDelt,
            ],
            Day::Chest => vec![P::HorizontalPush, P::HorizontalPush, P::ChestFly],
            Day::Back => vec![
                P::VerticalPull,
                P::HorizontalPull,
                P::HorizontalPull,
                P::VerticalPull,
            ],
            Day::Shoulders => vec![
                P::VerticalPush,
                P::LateralRaise,
                P::RearDelt,
                P::LateralRaise,
            ],
            Day::Arms => vec![P::Curl, P::TricepsExtension, P::Curl, P::TricepsExtension],
            Day::BackShoulders => vec![
                P::VerticalPull,
                P::HorizontalPull,
                P::VerticalPush,
                P::LateralRaise,
                P::RearDelt,
            ],
            Day::ChestArms => vec![P::HorizontalPush, P::ChestFly, P::TricepsExtension, P::Curl],
            Day::FullBody => vec![
                P::Squat,
                P::HorizontalPush,
                if alt {
                    P::HorizontalPull
                } else {
                    P::VerticalPull
                },
                P::Hinge,
                P::LateralRaise,
                P::HipThrust,
                P::TricepsExtension,
                P::Curl,
                P::CalfRaise,
                P::Core,
            ],
            Day::Upper => vec![
                P::HorizontalPush,
                P::VerticalPull,
                P::HorizontalPull,
                if alt { P::ChestFly } else { P::VerticalPush },
                P::LateralRaise,
                P::TricepsExtension,
                P::Curl,
            ],
            Day::Lower => vec![
                P::Squat,
                P::Hinge,
                P::LegCurl,
                P::HipThrust,
                P::LegExtension,
                P::CalfRaise,
                P::Core,
            ],
            Day::Push => vec![
                P::HorizontalPush,
                P::VerticalPush,
                P::ChestFly,
                P::LateralRaise,
                P::TricepsExtension,
            ],
            Day::Pull => vec![P::VerticalPull, P::HorizontalPull, P::RearDelt, P::Curl],
            Day::Legs => vec![
                P::Squat,
                P::Hinge,
                P::LegExtension,
                P::LegCurl,
                P::HipThrust,
                P::CalfRaise,
                P::Core,
            ],
        }
    }
}

/// The usual split, which trains each muscle at least twice a week.
/// Two or three days: full body. Four or more: split the body.
fn auto(days: u8) -> Vec<Day> {
    use Day::*;
    match days {
        0..=2 => vec![FullBody; 2],
        3 => vec![FullBody; 3],
        4 => vec![Upper, Lower, Upper, Lower],
        5 => vec![Upper, Lower, Push, Pull, Legs],
        _ => vec![Push, Pull, Legs, Push, Pull, Legs],
    }
}

/// Picks the exercise for a slot. Hypertrophy rotates variations across the
/// week. Strength keeps the barbell main lift on A and C days and varies on B days.
fn pick(
    pattern: Pattern,
    settings: &Settings,
    goal: Goal,
    variant: usize,
) -> Option<&'static Exercise> {
    let fits: Vec<&'static Exercise> = CATALOG
        .iter()
        .filter(|e| e.pattern == pattern && settings.allows(e))
        .collect();
    let main = fits.iter().copied().find(|e| e.main_lift);
    if let (Goal::Strength, Some(main)) = (goal, main) {
        let others: Vec<&'static Exercise> =
            fits.iter().copied().filter(|e| !e.main_lift).collect();
        if variant.is_multiple_of(2) || others.is_empty() {
            return Some(main);
        }
        return Some(others[(variant / 2) % others.len()]);
    }
    if fits.is_empty() {
        None
    } else {
        Some(fits[variant % fits.len()])
    }
}

pub fn generate(settings: &Settings) -> Plan {
    let (days, fallback) = settings.split.layout(settings.days);
    let sessions = build(settings, &days, &Volume::new());
    let warnings = fallback
        .into_iter()
        .chain(warnings(&sessions, settings))
        .collect();
    Plan {
        sessions,
        warnings,
        start_week: 0,
    }
}

/// `n` sessions for the rest of a week that changed. Sets already done this
/// week (`done`) count toward the targets, so the new sessions make up what
/// is missing. One session is full body.
pub fn rest_of_week(settings: &Settings, n: u8, done: &Volume) -> Vec<Session> {
    let days = if n <= 1 { vec![Day::FullBody] } else { auto(n) };
    build(settings, &days, done)
}

fn build(settings: &Settings, days: &[Day], done: &Volume) -> Vec<Session> {
    let cap = u32::from(settings.session_minutes.clamp(30, 120)) * 60;

    // 1. Lay out every session at minimum sets. Drop the lowest-priority
    //    slots if even that runs past the session length.
    let mut sessions = Vec::new();
    let mut max_sets: Vec<Vec<u8>> = Vec::new();
    for (i, &day) in days.iter().enumerate() {
        let variant = days[..i].iter().filter(|&&d| d == day).count();
        let repeats = days.iter().filter(|&&d| d == day).count() > 1;
        let name = if repeats {
            format!("{} {}", day.name(), char::from(b'A' + variant as u8))
        } else {
            day.name().to_string()
        };
        let variant = variant + day.offset();
        let goal = if day.power() {
            Goal::Strength
        } else {
            settings.goal
        };
        let mut exercises: Vec<PlannedExercise> = Vec::new();
        let mut maxes = Vec::new();
        for pattern in day.slots(variant) {
            // The first choice the session doesn't have yet.
            let Some(ex) = (variant..variant + CATALOG.len())
                .filter_map(|v| pick(pattern, settings, goal, v).map(|ex| settings.swapped(ex)))
                .find(|ex| !exercises.iter().any(|pe| pe.exercise_id == ex.id))
            else {
                continue;
            };
            let rx = prescription(goal, ex);
            exercises.push(PlannedExercise {
                exercise_id: ex.id.to_string(),
                sets: rx.min_sets,
                rep_min: rx.reps.0,
                rep_max: rx.reps.1,
                rir_min: rx.rir.0,
                rir_max: rx.rir.1,
                rest_s: rx.rest_s,
            });
            maxes.push(rx.max_sets);
        }
        let mut session = Session { name, exercises };
        while session.seconds() > cap && session.exercises.len() > 1 {
            session.exercises.pop();
            maxes.pop();
        }
        sessions.push(session);
        max_sets.push(maxes);
    }

    // 2. Add one set at a time to the muscle furthest below target, large
    //    muscles first, until every target is met or no session has time left.
    //    Focus muscles go first.
    while let Some((si, ei)) = next_set(&sessions, &max_sets, settings, cap, done) {
        sessions[si].exercises[ei].sets += 1;
    }
    sessions
}

fn next_set(
    sessions: &[Session],
    max_sets: &[Vec<u8>],
    settings: &Settings,
    cap: u32,
    done: &Volume,
) -> Option<(usize, usize)> {
    let volume = plan_volume(sessions);
    let mut needy: Vec<(Muscle, f32)> = Muscle::ALL
        .iter()
        .map(|&m| (m, settings.target(m) - sets(&volume, m) - sets(done, m)))
        .filter(|&(_, gap)| gap > 0.0)
        .collect();
    let rank = |m: Muscle| (!settings.focus.contains(&m), m.tier());
    needy.sort_by(|a, b| rank(a.0).cmp(&rank(b.0)).then(b.1.total_cmp(&a.1)));
    needy
        .iter()
        .find_map(|&(m, _)| best_slot(sessions, max_sets, m, cap))
}

/// Spare seconds in the session, then fewer sets first.
type SlotRank = (u32, std::cmp::Reverse<u8>);

/// A slot that trains `muscle` directly, in the session with the most spare
/// time. Ties go to the slot with fewer sets, so work spreads across exercises.
fn best_slot(
    sessions: &[Session],
    max_sets: &[Vec<u8>],
    muscle: Muscle,
    cap: u32,
) -> Option<(usize, usize)> {
    let mut best: Option<(SlotRank, (usize, usize))> = None;
    for (si, session) in sessions.iter().enumerate() {
        let used = session.seconds();
        for (ei, pe) in session.exercises.iter().enumerate() {
            let direct = exercise(&pe.exercise_id).is_some_and(|e| e.primary == muscle);
            if !direct || pe.sets >= max_sets[si][ei] || used + pe.set_seconds() > cap {
                continue;
            }
            let key = (cap - used, std::cmp::Reverse(pe.sets));
            if best.is_none_or(|(k, _)| key > k) {
                best = Some((key, (si, ei)));
            }
        }
    }
    best.map(|(_, slot)| slot)
}

fn warnings(sessions: &[Session], settings: &Settings) -> Vec<String> {
    let volume = plan_volume(sessions);
    let frequency = plan_frequency(sessions);
    let mut out = Vec::new();
    for m in Muscle::ALL {
        let target = settings.target(m);
        let v = sets(&volume, m);
        if v < target {
            out.push(format!(
                "{}: {} of {} weekly sets. Add a day, longer sessions or more equipment.",
                m.name(),
                fmt_sets(v),
                fmt_sets(target)
            ));
        }
        let f = frequency.get(&m).copied().unwrap_or(0);
        if f < 2 {
            out.push(format!(
                "{}: trained {f}x a week. Aim for at least 2.",
                m.name()
            ));
        }
    }
    out
}

#[cfg(test)]
mod invariants;

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(goal: Goal, days: u8, session_minutes: u16) -> Settings {
        Settings {
            goal,
            days,
            session_minutes,
            ..Settings::default()
        }
    }

    fn names(split: Split, days: u8) -> Vec<String> {
        let s = Settings {
            split,
            days,
            ..Settings::default()
        };
        generate(&s).sessions.into_iter().map(|x| x.name).collect()
    }

    #[test]
    fn each_split_lays_out_its_week() {
        use Split::*;
        let cases: &[(Split, u8, &[&str])] = &[
            (Auto, 4, &["Upper A", "Lower A", "Upper B", "Lower B"]),
            (
                FullBody,
                4,
                &["Full Body A", "Full Body B", "Full Body C", "Full Body D"],
            ),
            (UpperLower, 3, &["Upper A", "Lower", "Upper B"]),
            (PushPullLegs, 3, &["Push", "Pull", "Legs"]),
            (PushPullLegs, 4, &["Push A", "Pull", "Legs", "Push B"]),
            (
                PushPullLegs,
                5,
                &["Push A", "Pull A", "Legs", "Push B", "Pull B"],
            ),
            (
                PushPullLegs,
                6,
                &["Push A", "Pull A", "Legs A", "Push B", "Pull B", "Legs B"],
            ),
            (
                PushPullLegsUpperLower,
                5,
                &["Push", "Pull", "Legs", "Upper", "Lower"],
            ),
            (Arnold, 3, &["Chest & Back", "Shoulders & Arms", "Legs"]),
            (
                Arnold,
                6,
                &[
                    "Chest & Back A",
                    "Shoulders & Arms A",
                    "Legs A",
                    "Chest & Back B",
                    "Shoulders & Arms B",
                    "Legs B",
                ],
            ),
            (BodyPart, 5, &["Chest", "Back", "Shoulders", "Arms", "Legs"]),
            (
                Phul,
                4,
                &[
                    "Upper Power",
                    "Lower Power",
                    "Upper Hypertrophy",
                    "Lower Hypertrophy",
                ],
            ),
            (
                Phat,
                5,
                &[
                    "Upper Power",
                    "Lower Power",
                    "Back & Shoulders",
                    "Lower Hypertrophy",
                    "Chest & Arms",
                ],
            ),
        ];
        for &(split, days, want) in cases {
            assert!(split.fits(days), "{split:?} {days}");
            assert_eq!(names(split, days), want, "{split:?} {days}");
        }
    }

    #[test]
    fn a_split_that_does_not_fit_the_days_falls_back_and_says_so() {
        assert!(!Split::BodyPart.fits(4));
        let s = Settings {
            split: Split::BodyPart,
            days: 4,
            ..Settings::default()
        };
        let plan = generate(&s);
        assert_eq!(names(Split::BodyPart, 4), names(Split::Auto, 4));
        assert!(
            plan.warnings.contains(
                &"Body part split needs 5 days a week, so this plan uses the usual split for 4."
                    .to_string()
            ),
            "{:?}",
            plan.warnings
        );
    }

    #[test]
    fn power_days_train_the_main_lifts_heavy() {
        let s = Settings {
            split: Split::Phul,
            ..Settings::default()
        };
        let plan = generate(&s);
        let bench = |name: &str| {
            plan.sessions
                .iter()
                .find(|x| x.name == name)
                .unwrap()
                .exercises
                .iter()
                .find(|e| e.exercise_id == "bench-press")
                .cloned()
        };
        let heavy = bench("Upper Power").expect("the power day benches");
        assert_eq!(
            (heavy.sets, heavy.rep_min, heavy.rep_max, heavy.rest_s),
            (3, 3, 6, 180)
        );
        // The hypertrophy day presses something else, for more reps.
        assert!(bench("Upper Hypertrophy").is_none());
    }

    #[test]
    fn one_day_per_muscle_is_flagged_as_once_a_week() {
        let s = Settings {
            split: Split::BodyPart,
            days: 5,
            ..Settings::default()
        };
        let plan = generate(&s);
        assert!(
            plan.warnings
                .contains(&"Chest: trained 1x a week. Aim for at least 2.".to_string())
        );
        let chest = &plan.sessions[0];
        let ids: Vec<&str> = chest
            .exercises
            .iter()
            .map(|e| e.exercise_id.as_str())
            .collect();
        assert!(ids.len() >= 3, "{ids:?}");
    }

    #[test]
    fn settings_saved_before_splits_load_as_auto_and_save_the_same() {
        let old = serde_json::to_value(Settings::default()).unwrap();
        assert!(old.get("split").is_none());
        let back: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(back.split, Split::Auto);
    }

    #[test]
    fn the_warm_up_is_timed_apart_from_the_lifting() {
        let upper = Session {
            name: "Upper".into(),
            exercises: ["bench-press", "lat-pulldown", "seated-cable-row"]
                .into_iter()
                .map(|id| PlannedExercise {
                    exercise_id: id.into(),
                    sets: 3,
                    rep_min: 6,
                    rep_max: 10,
                    rir_min: 1,
                    rir_max: 3,
                    rest_s: 120,
                })
                .collect(),
        };
        // 5 min easy cardio, then arm circles, incline push-ups and arm swings.
        assert_eq!(upper.warm_up_minutes(), 8);
        // 9 sets of 45 s work and 2 min rest.
        assert_eq!(upper.minutes(), 25);
    }

    #[test]
    fn full_gym_plans_meet_every_target() {
        // Heavy main lifts rest 3 min, so 3-day strength needs longer sessions.
        let cases = [
            (Goal::Hypertrophy, 3, 75),
            (Goal::Strength, 3, 90),
            (Goal::Hypertrophy, 4, 60),
            (Goal::Strength, 4, 60),
            (Goal::Hypertrophy, 5, 60),
            (Goal::Strength, 5, 60),
            (Goal::Hypertrophy, 6, 60),
            (Goal::Strength, 6, 60),
        ];
        for (goal, days, minutes) in cases {
            let plan = generate(&settings(goal, days, minutes));
            assert!(
                plan.warnings.is_empty(),
                "{goal:?} {days}d {minutes}min: {:?}",
                plan.warnings
            );
            assert_eq!(plan.sessions.len(), usize::from(days));
        }
    }

    #[test]
    fn the_rest_of_a_week_has_the_sessions_asked_for_within_the_time_cap() {
        let mut done = Volume::new();
        done.insert(Muscle::Chest, 6.0);
        for goal in [Goal::Hypertrophy, Goal::Strength] {
            for n in 1..=6 {
                let s = settings(goal, 4, 45);
                let sessions = rest_of_week(&s, n, &done);
                assert_eq!(sessions.len(), usize::from(n));
                for session in &sessions {
                    assert!(!session.exercises.is_empty());
                    assert!(
                        session.seconds() <= 45 * 60,
                        "{} takes {} min",
                        session.name,
                        session.minutes()
                    );
                }
            }
        }
        // Sets already done count: chest needs fewer than with nothing done.
        let s = Settings::default();
        let chest = |done: &Volume| sets(&plan_volume(&rest_of_week(&s, 2, done)), Muscle::Chest);
        assert!(chest(&done) < chest(&Volume::new()));
    }

    #[test]
    fn sessions_never_run_past_the_time_cap() {
        for goal in [Goal::Hypertrophy, Goal::Strength] {
            for days in 2..=6 {
                for minutes in [45, 60, 75, 90] {
                    for s in generate(&settings(goal, days, minutes)).sessions {
                        assert!(
                            s.seconds() <= u32::from(minutes) * 60,
                            "{} takes {} min",
                            s.name,
                            s.minutes()
                        );
                        assert!(!s.exercises.is_empty());
                    }
                }
            }
        }
    }

    #[test]
    fn short_plans_say_what_they_miss() {
        let plan = generate(&settings(Goal::Hypertrophy, 2, 45));
        assert!(!plan.warnings.is_empty());
    }

    #[test]
    fn strength_main_lifts_are_heavy_and_three_sets() {
        let plan = generate(&settings(Goal::Strength, 4, 75));
        let mains: Vec<&PlannedExercise> = plan
            .sessions
            .iter()
            .flat_map(|s| &s.exercises)
            .filter(|pe| exercise(&pe.exercise_id).is_some_and(|e| e.main_lift))
            .collect();
        let ids: Vec<&str> = mains.iter().map(|pe| pe.exercise_id.as_str()).collect();
        for lift in ["back-squat", "bench-press", "deadlift", "overhead-press"] {
            assert!(ids.contains(&lift), "{lift} missing from {ids:?}");
        }
        for pe in mains {
            assert_eq!((pe.sets, pe.rep_min, pe.rep_max, pe.rest_s), (3, 3, 6, 180));
        }
    }

    #[test]
    fn effort_and_rest_follow_the_evidence() {
        let plan = generate(&Settings::default());
        for pe in plan.sessions.iter().flat_map(|s| &s.exercises) {
            assert!(pe.rir_max <= 3, "{} too far from failure", pe.exercise_id);
            assert!(pe.rest_s >= 90, "{} rests under 90 s", pe.exercise_id);
        }
    }

    #[test]
    fn bodyweight_only_still_builds_a_plan() {
        let plan = generate(&Settings {
            equipment: vec![],
            ..Settings::default()
        });
        assert_eq!(plan.sessions.len(), usize::from(Settings::default().days));
        for pe in plan.sessions.iter().flat_map(|s| &s.exercises) {
            let ex = exercise(&pe.exercise_id).unwrap();
            assert!(ex.equipment.is_empty(), "{} needs equipment", ex.id);
        }
    }

    #[test]
    fn hypertrophy_rotates_exercises_across_the_week() {
        let plan = generate(&settings(Goal::Hypertrophy, 3, 60));
        let squats: Vec<&str> = plan
            .sessions
            .iter()
            .map(|s| s.exercises[0].exercise_id.as_str())
            .collect();
        assert_eq!(squats, ["back-squat", "leg-press", "hack-squat"]);
    }

    fn ids(plan: &Plan) -> Vec<&str> {
        plan.sessions
            .iter()
            .flat_map(|s| &s.exercises)
            .map(|pe| pe.exercise_id.as_str())
            .collect()
    }

    #[test]
    fn focus_muscles_get_more_sets_and_a_higher_target() {
        let plain = Settings::default();
        let focus = Settings {
            focus: vec![Muscle::Chest],
            ..Settings::default()
        };
        assert_eq!(focus.target(Muscle::Chest), 14.0);
        assert_eq!(focus.target(Muscle::Back), 10.0);
        let chest = |s: &Settings| sets(&plan_volume(&generate(s).sessions), Muscle::Chest);
        assert!(chest(&focus) >= 14.0, "chest got {}", chest(&focus));
        assert!(chest(&focus) > chest(&plain));
        // The ceiling stays at 20.
        let high = Settings {
            weekly_sets: 18,
            ..focus
        };
        assert_eq!(high.target(Muscle::Chest), 20.0);
    }

    #[test]
    fn spared_joints_leave_out_the_exercises_that_load_them() {
        for joint in Joint::ALL {
            let s = Settings {
                spare: vec![joint],
                ..Settings::default()
            };
            for id in ids(&generate(&s)) {
                assert!(!strains(id).contains(&joint), "{id} strains {joint:?}");
            }
        }
        // Sparing the knees with no machines leaves no squat, and the plan says so.
        let s = Settings {
            spare: vec![Joint::Knees],
            equipment: vec![Equipment::Barbell, Equipment::Dumbbell, Equipment::Bench],
            ..Settings::default()
        };
        let plan = generate(&s);
        assert!(
            plan.warnings.iter().any(|w| w.starts_with("Quads:")),
            "{:?}",
            plan.warnings
        );
    }

    #[test]
    fn swaps_for_good_survive_a_new_plan() {
        let mut s = Settings::default();
        assert!(ids(&generate(&s)).contains(&"bench-press"));
        s.record_swap("bench-press", "db-bench-press");
        let plan = generate(&s);
        let plan = ids(&plan);
        assert!(!plan.contains(&"bench-press") && plan.contains(&"db-bench-press"));
        // Swapping again follows the chain, and swapping back clears it.
        s.record_swap("db-bench-press", "machine-chest-press");
        assert_eq!(
            s.swaps.get("bench-press").map(String::as_str),
            Some("machine-chest-press")
        );
        s.record_swap("machine-chest-press", "bench-press");
        assert_eq!(s.swaps.get("bench-press"), None);
        // A swap to an exercise the equipment no longer allows is ignored.
        let mut s = Settings::default();
        s.record_swap("bench-press", "machine-chest-press");
        s.equipment.retain(|e| *e != Equipment::Machine);
        assert!(!ids(&generate(&s)).contains(&"machine-chest-press"));
    }

    #[test]
    fn settings_from_before_these_options_still_load_and_keep_their_format() {
        let old = r#"{"goal":"Hypertrophy","days":4,"session_minutes":60,"weekly_sets":10,"equipment":["Barbell"]}"#;
        let s: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(s.block_weeks, DEFAULT_BLOCK_WEEKS);
        assert!(s.focus.is_empty() && s.spare.is_empty() && s.swaps.is_empty());
        assert_eq!(serde_json::to_string(&s).unwrap(), old);
    }
}
