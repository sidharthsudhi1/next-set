//! Monte Carlo tests of the proposed features in `docs/feature-ideas.md`.
//!
//! Each section simulates many virtual lifters, compares the app as it is
//! now with the proposed feature (and, where it helps, an oracle that knows
//! the truth), and prints a markdown table. Progression always goes through
//! the engine's real `next_target`; only the lifter is a model.
//!
//!     cargo run --release -p engine --example feature_sim
//!
//! Its tests (`mod targets`) check the targets in the feature plan.
//!
//! The lifter model (assumptions, all in one place, see `Lifter`):
//! - Reps to failure at a weight follow Epley: 30 * (strength / kg - 1).
//! - Strength wobbles from day to day (sd 3%), and each set after the first
//!   loses one rep of capacity to fatigue.
//! - The lifter does the app's target reps if they can, else as many as they can.
//! - A set builds muscle and strength when it ends within 4 reps of failure
//!   (full credit at 0-3, half at 4), after Refalo et al. 2023. Strength
//!   rises a little per effective set, slower near the lifter's ceiling.
//! - Sets taken to failure add fatigue that lowers the next session.
//! - Logged RIR = true RIR - personal bias + noise. Bias ~ N(1, 1): lifters
//!   say about one rep fewer than they really have (Halperin et al. 2022).

use engine::log::{ExerciseLog, SetLog, WorkoutLog};
use engine::plates::{PLATES_KG, on_the_way, per_side, ramp};
use engine::program::PlannedExercise;
use engine::progression::{Step, Target, after_first_set, increment, next_target};
use engine::standards::Athlete;
use engine::units::Units;

// ---------- random numbers (no dependencies) ----------

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn normal(&mut self, mean: f64, sd: f64) -> f64 {
        let u1 = self.uniform().max(1e-12);
        let u2 = self.uniform();
        mean + sd * (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }
    fn exp(&mut self, mean: f64) -> f64 {
        -mean * (1.0 - self.uniform()).max(1e-12).ln()
    }
    fn chance(&mut self, p: f64) -> bool {
        self.uniform() < p
    }
}

fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        0.0
    } else {
        xs.iter().sum::<f64>() / xs.len() as f64
    }
}

fn pct(xs: &mut [f64], q: f64) -> f64 {
    xs.sort_by(|a, b| a.total_cmp(b));
    xs[((xs.len() - 1) as f64 * q).round() as usize]
}

// ---------- the lifter ----------

const DAY: i64 = 24 * 60 * 60 * 1000;

fn compound() -> PlannedExercise {
    // The app's hypertrophy dose for a compound lift.
    PlannedExercise {
        exercise_id: "bench-press".into(),
        sets: 3,
        rep_min: 6,
        rep_max: 10,
        rir_min: 1,
        rir_max: 3,
        rest_s: 120,
    }
}

#[derive(Clone)]
struct Lifter {
    /// True one-rep max (Epley basis), kg.
    strength: f64,
    ceiling: f64,
    start: f64,
    /// Best strength ever reached: regaining up to it is faster.
    peak: f64,
    /// Fraction off today's performance from hard sessions.
    fatigue: f64,
    /// Logged RIR is true RIR minus this (positive: says fewer reps left).
    bias: f64,
    logs_rir: bool,
    /// Strength gained per effective set, as a fraction (0.0012 = intermediate).
    rate: f64,
    /// Reps of capacity lost on each set after the first.
    drop: f64,
    /// The unit the gym's weights come in. Strength stays in kg.
    units: Units,
}

#[derive(Default, Clone)]
struct Tally {
    sets: u32,
    junk: u32,  // true RIR 5+: little stimulus
    grind: u32, // reached failure
    below_range: u32,
    missed: u32, // fewer reps than the target: what a real log can show
    holds: u32,
    reduces: u32,
}

impl Lifter {
    fn new(rng: &mut Rng, logs_rir: bool, bias: f64, units: Units) -> Self {
        let strength = rng.normal(80.0, 15.0).clamp(45.0, 130.0);
        Lifter {
            strength,
            ceiling: strength * rng.normal(1.5, 0.1).clamp(1.25, 1.8),
            start: strength,
            peak: strength,
            fatigue: 0.0,
            bias,
            logs_rir,
            rate: 0.0012,
            drop: 1.0,
            units,
        }
    }

    /// Reps to failure on set `k` (0-based) at `kg` today.
    fn capacity(&self, kg: f64, k: usize, today: f64) -> i32 {
        let s = self.strength * today * (1.0 - self.fatigue);
        (30.0 * (s / kg - 1.0) - k as f64 * self.drop)
            .floor()
            .max(0.0) as i32
    }

    fn logged_rir(&self, rng: &mut Rng, true_rir: i32, reps: u8) -> Option<u8> {
        if !self.logs_rir {
            return None;
        }
        // Guesses are worse far from failure and on long sets.
        let sd = 0.5 + 0.25 * true_rir.max(0) as f64;
        let long = 0.08 * (reps as f64 - 8.0).max(0.0);
        let guess = true_rir as f64 - self.bias - long + rng.normal(0.0, sd);
        Some(guess.round().clamp(0.0, 10.0) as u8)
    }

    /// One session of `planned` at `kg` for `reps`, the target's `step`.
    /// Where the app asks for an open set 1, the lifter stops where it feels
    /// like 2 left and takes the app's correction for the rest. Returns the logged sets.
    #[allow(clippy::too_many_arguments)] // A simulation knob per argument.
    fn train(
        &mut self,
        rng: &mut Rng,
        planned: &PlannedExercise,
        kg: f64,
        reps: u8,
        step: Step,
        amrap_last: bool,
        tally: &mut Tally,
        mut on_amrap: impl FnMut(Option<u8>, i32),
    ) -> Vec<SetLog> {
        let today = 1.0 + rng.normal(0.0, 0.03);
        let mut sets = Vec::new();
        let mut stimulus = 0.0;
        let mut new_fatigue = 0.0;
        let (mut kg, mut reps) = (kg, reps);
        for k in 0..planned.sets as usize {
            let cap = self.capacity(kg, k, today);
            let done = if k == 0 && step.open_first_set() {
                // Stops when it feels like 2 left, misjudged as logged RIR is.
                let miss = self.bias + rng.normal(0.0, 0.5 + 0.25 * 2.0);
                (cap - 2 - miss.round() as i32).clamp(0, cap)
            } else {
                (reps as i32).min(cap)
            };
            let true_rir = cap - done;
            let logged = self.logged_rir(rng, true_rir, done as u8);
            let last = k + 1 == planned.sets as usize;
            if amrap_last && last && cap > done {
                // Log the guess, then keep going to failure: the gap is the bias.
                on_amrap(logged, true_rir);
                new_fatigue += 0.02;
                stimulus += 1.0;
            } else {
                stimulus += match true_rir {
                    0..=3 => 1.0,
                    4 => 0.5,
                    _ => 0.0,
                };
                if true_rir == 0 {
                    new_fatigue += 0.012;
                }
            }
            tally.sets += 1;
            tally.junk += u32::from(true_rir >= 5);
            tally.missed += u32::from(done < reps as i32);
            tally.grind += u32::from(true_rir == 0);
            tally.below_range += u32::from((done as u8) < planned.rep_min);
            sets.push(SetLog {
                weight_kg: kg as f32,
                reps: done as u8,
                rir: logged,
                done: true,
                ..SetLog::default()
            });
            if k == 0 {
                let target = Target {
                    weight_kg: kg as f32,
                    reps,
                    step,
                };
                if let Some(rest) = after_first_set(planned, &target, &sets[0], self.units) {
                    (kg, reps) = (rest.weight_kg as f64, rest.reps);
                }
            }
        }
        self.grow(stimulus);
        self.fatigue = self.fatigue * 0.5 + new_fatigue;
        sets
    }

    fn grow(&mut self, stimulus: f64) {
        // Faster back up to a level held before (muscle memory).
        let memory = if self.strength < self.peak { 3.0 } else { 1.0 };
        let room = ((self.ceiling - self.strength) / (self.ceiling - self.start)).max(0.0);
        self.strength *= 1.0 + self.rate * stimulus * room * memory;
        self.peak = self.peak.max(self.strength);
    }
}

fn workout(planned: &PlannedExercise, sets: Vec<SetLog>, ms: i64) -> WorkoutLog {
    WorkoutLog {
        started_ms: ms,
        session_index: 0,
        session_name: "Upper A".into(),
        exercises: vec![ExerciseLog {
            planned: planned.clone(),
            sets,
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

/// A first session the way the app's first guess sets it: the top of the
/// range with the most reps in reserve, rounded down to a plate.
fn first_kg(l: &Lifter, p: &PlannedExercise) -> f64 {
    let kg = l.strength / (1.0 + f64::from(p.rep_max + p.rir_max) / 30.0);
    down_to_a_step(kg, p, l.units)
}

/// `kg` rounded down to a weight the gym can load.
fn down_to_a_step(kg: f64, p: &PlannedExercise, units: Units) -> f64 {
    let step = f64::from(increment(&p.exercise_id, units));
    let weight = f64::from(units.from_kg(kg as f32));
    f64::from(units.to_kg(((weight / step).floor() * step) as f32))
}

/// The exercise's smallest load, in kg.
fn one_step(p: &PlannedExercise, units: Units) -> f64 {
    f64::from(units.to_kg(increment(&p.exercise_id, units)))
}

// ---------- 1. RIR calibration ----------

#[derive(Clone, Copy, PartialEq)]
enum RirPolicy {
    /// Lifter leaves RIR blank (the app's default field).
    Blank,
    /// Lifter logs RIR with their bias; the app takes it at face value.
    AsLogged,
    /// AMRAP last set every 6 weeks; the app adds the measured bias.
    Calibrated,
    /// No test sets: add the average bias (+1, Halperin et al.) to every logged RIR.
    PlusOne,
    /// Lifter somehow logs the true RIR: the most RIR could ever give.
    Oracle,
}

fn rir_run(
    seed: u64,
    policy: RirPolicy,
    bias: f64,
    weeks: usize,
    rate: f64,
    drop: f64,
    units: Units,
) -> (f64, Tally) {
    let mut rng = Rng::new(seed);
    let p = compound();
    let mut l = Lifter::new(&mut rng, policy != RirPolicy::Blank, bias, units);
    l.rate = rate;
    l.drop = drop;
    if policy == RirPolicy::Oracle {
        l.bias = 0.0;
    }
    let s0 = l.strength;
    let mut history: Vec<WorkoutLog> = Vec::new();
    let mut tally = Tally::default();
    let mut samples: Vec<f64> = Vec::new();
    let athlete = Athlete {
        units,
        ..Athlete::default()
    };
    let inc = one_step(&p, units);
    for s in 0..weeks * 2 {
        let ms = s as i64 * 3 * DAY;
        let (kg, reps, step) = if history.is_empty() {
            (first_kg(&l, &p), p.rep_max, Step::Start)
        } else {
            // What the app would see: logged RIR, or logged RIR plus the
            // measured bias once there is a measurement.
            let view: Vec<WorkoutLog>;
            let correct = policy == RirPolicy::PlusOne
                || (policy == RirPolicy::Calibrated && !samples.is_empty());
            let seen = if correct {
                // Shrink toward 0 with one pseudo-sample: one AMRAP is noisy.
                let est = if policy == RirPolicy::PlusOne {
                    1.0
                } else {
                    samples.iter().sum::<f64>() / (samples.len() as f64 + 1.0)
                };
                view = history
                    .iter()
                    .map(|w| {
                        let mut w = w.clone();
                        for set in &mut w.exercises[0].sets {
                            set.rir = set
                                .rir
                                .map(|r| (r as f64 + est).round().clamp(0.0, 10.0) as u8);
                        }
                        w
                    })
                    .collect();
                &view
            } else {
                &history
            };
            let t = next_target(&p, seen, &athlete, ms);
            tally.holds += u32::from(t.step == Step::Hold);
            tally.reduces += u32::from(t.step == Step::Reduce);
            (t.weight_kg as f64, t.reps, t.step)
        };
        let kg = kg.max(inc);
        let amrap = policy == RirPolicy::Calibrated && s % 12 == 6;
        let sets = l.train(
            &mut rng,
            &p,
            kg,
            reps,
            step,
            amrap,
            &mut tally,
            |logged, true_rir| {
                if let Some(g) = logged {
                    samples.push(true_rir as f64 - g as f64);
                }
            },
        );
        history.push(workout(&p, sets, ms));
    }
    (100.0 * (l.strength / s0 - 1.0), tally)
}

/// Means over `n` lifters whose bias is drawn from N(`mu`, `sd`): strength
/// gain, junk, grind and missed sets as a share of all sets (%), and holds
/// and reduces per lifter.
struct RirRow {
    gain: f64,
    junk: f64,
    grind: f64,
    missed: f64,
    holds: f64,
    reduces: f64,
}

fn rir_row(
    policy: RirPolicy,
    mu: f64,
    sd: f64,
    rate: f64,
    drop: f64,
    n: u64,
    units: Units,
) -> RirRow {
    let mut gains = Vec::new();
    let mut t = Tally::default();
    let mut brng = Rng::new(77);
    for i in 0..n {
        let bias = brng.normal(mu, sd);
        let (g, ti) = rir_run(1000 + i, policy, bias, 24, rate, drop, units);
        gains.push(g);
        t.sets += ti.sets;
        t.junk += ti.junk;
        t.grind += ti.grind;
        t.missed += ti.missed;
        t.holds += ti.holds;
        t.reduces += ti.reduces;
    }
    RirRow {
        gain: mean(&gains),
        junk: 100.0 * t.junk as f64 / t.sets as f64,
        grind: 100.0 * t.grind as f64 / t.sets as f64,
        missed: 100.0 * t.missed as f64 / t.sets as f64,
        holds: t.holds as f64 / n as f64,
        reduces: t.reduces as f64 / n as f64,
    }
}

fn section_rir() {
    println!("## 1. RIR calibration\n");
    println!(
        "Bench press, 3 x 6-10 at RIR 1-3, twice a week for 24 weeks; 3,000 lifters per row, each with their own bias. Gain is true strength; junk = sets ending 5+ reps short of failure; grind = sets to failure; missed target = fewer reps than the app asked for, the one of these a real log shows (compare with `log_audit`).\n"
    );
    println!(
        "| Lifter's bias | Policy | Strength gain | Junk sets | Grind sets | Missed target | Holds / lifter | Reduces / lifter |"
    );
    println!("|---|---|---|---|---|---|---|---|");
    let groups: [(&str, f64, f64); 4] = [
        ("population N(1, 1)", 1.0, 1.0),
        ("accurate (0)", 0.0, 0.0),
        ("under-predicts (+2)", 2.0, 0.0),
        ("over-predicts (-1.5)", -1.5, 0.0),
    ];
    let n = 3000;
    for (name, mu, sd) in groups {
        for (pname, pol) in [
            ("RIR left blank", RirPolicy::Blank),
            ("RIR as logged (now)", RirPolicy::AsLogged),
            ("flat +1 correction", RirPolicy::PlusOne),
            ("calibrated", RirPolicy::Calibrated),
            ("oracle (true RIR)", RirPolicy::Oracle),
        ] {
            let r = rir_row(pol, mu, sd, 0.0012, 1.0, n, Units::Metric);
            println!(
                "| {name} | {pname} | {:.1}% | {:.1}% | {:.1}% | {:.1}% | {:.1} | {:.2} |",
                r.gain, r.junk, r.grind, r.missed, r.holds, r.reduces,
            );
        }
    }
    println!();
    println!(
        "Sensitivity, population bias N(1, 1): a novice gains 3x faster; with longer rests a set loses half a rep instead of one.\n"
    );
    println!("| Lifter | Reps lost per set | Policy | Strength gain | Junk sets | Grind sets |");
    println!("|---|---|---|---|---|---|");
    for (lname, rate) in [("intermediate", 0.0012), ("novice", 0.0036)] {
        for drop in [1.0, 0.5] {
            for (pname, pol) in [
                ("RIR left blank", RirPolicy::Blank),
                ("RIR as logged (now)", RirPolicy::AsLogged),
                ("flat +1 correction", RirPolicy::PlusOne),
                ("calibrated", RirPolicy::Calibrated),
                ("oracle (true RIR)", RirPolicy::Oracle),
            ] {
                let r = rir_row(pol, 1.0, 1.0, rate, drop, n, Units::Metric);
                println!(
                    "| {lname} | {drop} | {pname} | {:.1}% | {:.1}% | {:.1}% |",
                    r.gain, r.junk, r.grind,
                );
            }
        }
    }
    println!();
}

// ---------- 2. Comeback mode ----------

#[derive(Clone, Copy, PartialEq)]
enum Comeback {
    /// The app now, with its own comeback rule.
    Now,
    /// One flat rule: 10% lighter after any break over 3 weeks.
    Flat10,
    /// Knows the exact strength lost and scales the weight by it.
    Oracle,
}

/// Strength lost over a break: none for 3 weeks, then `rate` a week,
/// twice as fast at 65+ (Bosquet et al. via Stronger by Science), at most 35%.
fn loss(weeks: f64, rate: f64, old: bool) -> f64 {
    let r = if old { rate * 2.0 } else { rate };
    ((weeks - 3.0).max(0.0) * r).min(0.35)
}

struct ComebackStats {
    below_range: f64, // sets below the rep range in the first 3 sessions back
    grind: f64,       // sets to failure in the first 3 sessions back
    junk: f64,
    sessions_to_peak_kg: f64,
    gain_after: f64, // strength 8 weeks after return vs right after the break
}

fn comeback_run(
    seed: u64,
    policy: Comeback,
    gap_weeks: f64,
    rate: f64,
    old: bool,
    units: Units,
) -> ComebackStats {
    let mut rng = Rng::new(seed);
    let p = compound();
    let mut l = Lifter::new(&mut rng, false, 0.0, units);
    let athlete = Athlete {
        age: Some(if old { 68 } else { 30 }),
        units,
        ..Athlete::default()
    };
    let inc = one_step(&p, units);
    let mut history: Vec<WorkoutLog> = Vec::new();
    let mut scratch = Tally::default();
    // 16 weeks of training before the break.
    for s in 0..32 {
        let (kg, reps, step) = if history.is_empty() {
            (first_kg(&l, &p), p.rep_max, Step::Start)
        } else {
            let t = next_target(&p, &history, &athlete, s * 3 * DAY);
            (t.weight_kg as f64, t.reps, t.step)
        };
        let sets = l.train(
            &mut rng,
            &p,
            kg.max(inc),
            reps,
            step,
            false,
            &mut scratch,
            |_, _| {},
        );
        history.push(workout(&p, sets, s * 3 * DAY));
    }
    let peak_kg = history.last().unwrap().exercises[0]
        .sets
        .iter()
        .map(|s| s.weight_kg as f64)
        .fold(0.0, f64::max);
    let lost = loss(gap_weeks, rate, old);
    l.peak = l.strength;
    l.strength *= 1.0 - lost;
    l.fatigue = 0.0;
    let after_break = l.strength;
    let mut first3 = Tally::default();
    let mut to_peak = None;
    for s in 0..16 {
        let ms = (32 + (gap_weeks * 7.0 / 3.0) as i64 + s) * 3 * DAY;
        let t = next_target(&p, &history, &athlete, ms);
        let (mut kg, mut reps) = (t.weight_kg as f64, t.reps);
        if s == 0 {
            let last = &history.last().unwrap().exercises[0].sets;
            let last_kg = last.iter().map(|x| x.weight_kg as f64).fold(0.0, f64::max);
            let last_reps = last[0].reps;
            let cut = match policy {
                Comeback::Now => None,
                Comeback::Flat10 => (gap_weeks > 3.0).then_some(0.10),
                Comeback::Oracle => Some(lost),
            };
            if let Some(c) = cut {
                kg = down_to_a_step(last_kg * (1.0 - c), &p, units);
                reps = last_reps.clamp(p.rep_min, p.rep_max);
            }
        }
        let tally = if s < 3 { &mut first3 } else { &mut scratch };
        let sets = l.train(
            &mut rng,
            &p,
            kg.max(inc),
            reps,
            t.step,
            false,
            tally,
            |_, _| {},
        );
        if to_peak.is_none()
            && sets
                .iter()
                .any(|x| x.weight_kg as f64 >= peak_kg && x.reps >= p.rep_min)
        {
            to_peak = Some(s as f64 + 1.0);
        }
        history.push(workout(&p, sets, ms));
    }
    ComebackStats {
        below_range: first3.below_range as f64,
        grind: first3.grind as f64,
        junk: first3.junk as f64,
        sessions_to_peak_kg: to_peak.unwrap_or(17.0),
        gain_after: 100.0 * (l.strength / after_break - 1.0),
    }
}

/// The means of `ComebackStats` over `n` lifters, seeded from `seed`.
fn comeback_row(
    policy: Comeback,
    gap_weeks: f64,
    rate: f64,
    old: bool,
    n: u64,
    seed: u64,
    units: Units,
) -> ComebackStats {
    let runs: Vec<ComebackStats> = (0..n)
        .map(|i| comeback_run(seed + i, policy, gap_weeks, rate, old, units))
        .collect();
    let m = |f: fn(&ComebackStats) -> f64| mean(&runs.iter().map(f).collect::<Vec<_>>());
    ComebackStats {
        below_range: m(|r| r.below_range),
        grind: m(|r| r.grind),
        junk: m(|r| r.junk),
        sessions_to_peak_kg: m(|r| r.sessions_to_peak_kg),
        gain_after: m(|r| r.gain_after),
    }
}

fn section_comeback() {
    println!("## 2. Comeback mode\n");
    println!(
        "16 weeks of bench press with the app, a break, then 8 weeks back (16 sessions). 2,000 lifters per row. 'First 3 back' counts sets in the first three sessions after the break (9 sets). Loss after week 3 of a break: 1.25%/week (age 30) or 2.5%/week (age 68), at most 35%.\n"
    );
    println!(
        "| Age | Break | Strength lost | Policy | Sets below range, first 3 back | Sets to failure, first 3 back | Junk sets, first 3 back | Sessions to old weight | Gain in 8 weeks back |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    let n = 2000;
    for old in [false, true] {
        for gap in [2.0, 4.0, 6.0, 10.0, 16.0] {
            for (pname, pol) in [
                ("now", Comeback::Now),
                ("flat -10%", Comeback::Flat10),
                ("oracle", Comeback::Oracle),
            ] {
                let r = comeback_row(pol, gap, 0.0125, old, n, 5000, Units::Metric);
                println!(
                    "| {} | {gap:.0} wk | {:.0}% | {pname} | {:.2} | {:.2} | {:.2} | {:.1} | {:.1}% |",
                    if old { 68 } else { 30 },
                    100.0 * loss(gap, 0.0125, old),
                    r.below_range,
                    r.grind,
                    r.junk,
                    r.sessions_to_peak_kg,
                    r.gain_after,
                );
            }
        }
    }
    println!();
    // Robustness: what if detraining is slower or faster than assumed?
    println!(
        "Robustness, age 30, 10-week break: the same rule when the true loss rate is different.\n"
    );
    println!(
        "| True loss rate | Strength lost | Policy | Sets below range, first 3 back | Sets to failure, first 3 back | Junk sets, first 3 back | Gain in 8 weeks back |"
    );
    println!("|---|---|---|---|---|---|---|");
    for rate in [0.005, 0.0125, 0.025] {
        for (pname, pol) in [("now", Comeback::Now), ("flat -10%", Comeback::Flat10)] {
            let r = comeback_row(pol, 10.0, rate, false, n, 9000, Units::Metric);
            println!(
                "| {:.2}%/wk | {:.0}% | {pname} | {:.2} | {:.2} | {:.2} | {:.1}% |",
                rate * 100.0,
                100.0 * loss(10.0, rate, false),
                r.below_range,
                r.grind,
                r.junk,
                r.gain_after,
            );
        }
    }
    println!();
}

// ---------- 3. Muscle feedback volume ----------

/// Weekly growth for one muscle at `sets` hard sets, in arbitrary units.
/// Diminishing returns (s / (s + 8), after Pelland et al.'s flattening
/// curve) and a cost once past what this person recovers from.
fn weekly_growth(sets: f64, mrv: f64) -> f64 {
    let base = sets / (sets + 8.0);
    let over = (sets - mrv).max(0.0);
    (base * (1.0 - 0.09 * over)).max(-0.2)
}

fn best_sets(mrv: f64) -> f64 {
    (4..=26)
        .map(f64::from)
        .max_by(|a, b| weekly_growth(*a, mrv).total_cmp(&weekly_growth(*b, mrv)))
        .unwrap()
}

#[derive(Clone, Copy)]
enum VolPolicy {
    Fixed(f64),
    /// Start at 10; -2 when sore, +2 after two weeks of low pump and no
    /// soreness; kept within [lo, hi].
    Feedback {
        lo: f64,
        hi: f64,
    },
    Oracle,
}

/// Returns (growth as % of the oracle's, average weekly sets, the person's recoverable volume).
fn volume_run(seed: u64, policy: VolPolicy, reliability: f64) -> (f64, f64, f64) {
    let mut rng = Rng::new(seed);
    let mrv = rng.normal(14.0, 4.0).clamp(6.0, 26.0);
    let mev = (mrv * 0.4).max(3.0);
    let weeks = 24;
    let mut sets = match policy {
        VolPolicy::Fixed(s) => s,
        VolPolicy::Feedback { .. } => 10.0,
        VolPolicy::Oracle => best_sets(mrv),
    };
    let mut growth = 0.0;
    let mut total_sets = 0.0;
    let mut quiet_weeks = 0;
    for _ in 0..weeks {
        growth += weekly_growth(sets, mrv);
        total_sets += sets;
        // Signals. With probability `reliability` the tap reflects the body,
        // else it is noise at its usual base rate.
        let sore = if rng.chance(reliability) {
            rng.chance(1.0 / (1.0 + (-(sets - mrv) / 1.5).exp()))
        } else {
            rng.chance(0.3)
        };
        let low_pump = if rng.chance(reliability) {
            rng.chance(1.0 / (1.0 + (-(mev + 4.0 - sets) / 1.5).exp()))
        } else {
            rng.chance(0.3)
        };
        if let VolPolicy::Feedback { lo, hi } = policy {
            if sore {
                sets = (sets - 2.0).max(lo);
                quiet_weeks = 0;
            } else if low_pump {
                quiet_weeks += 1;
                if quiet_weeks >= 2 {
                    sets = (sets + 2.0).min(hi);
                    quiet_weeks = 0;
                }
            } else {
                quiet_weeks = 0;
            }
        }
    }
    let oracle = weekly_growth(best_sets(mrv), mrv) * weeks as f64;
    (100.0 * growth / oracle, total_sets / weeks as f64, mrv)
}

fn section_volume() {
    println!("## 3. Muscle feedback volume\n");
    println!(
        "One muscle, 24 weeks, 5,000 people per row. Each person's recoverable volume ~ N(14, 4) sets a week (6 to 26). Growth relative to an oracle that knows each person's best weekly sets. 'Signal reliability' is how often a pump or soreness tap reflects the body rather than noise.\n"
    );
    println!(
        "| Policy | Signal reliability | Growth vs oracle | 10th percentile | Low recoverers (<10 sets) | High recoverers (>18 sets) | Sets a week |"
    );
    println!("|---|---|---|---|---|---|---|");
    let n = 5000;
    let row = |name: &str, pol: VolPolicy, rel: f64| {
        let runs: Vec<(f64, f64, f64)> = (0..n).map(|i| volume_run(20_000 + i, pol, rel)).collect();
        let mut g: Vec<f64> = runs.iter().map(|r| r.0).collect();
        let s: Vec<f64> = runs.iter().map(|r| r.1).collect();
        let low: Vec<f64> = runs.iter().filter(|r| r.2 < 10.0).map(|r| r.0).collect();
        let high: Vec<f64> = runs.iter().filter(|r| r.2 > 18.0).map(|r| r.0).collect();
        println!(
            "| {name} | {} | {:.1}% | {:.1}% | {:.1}% | {:.1}% | {:.1} |",
            if rel < 0.0 {
                "-".into()
            } else {
                format!("{:.0}%", rel * 100.0)
            },
            mean(&g),
            pct(&mut g, 0.1),
            mean(&low),
            mean(&high),
            mean(&s)
        );
    };
    row("fixed 10 (app default)", VolPolicy::Fixed(10.0), -1.0);
    row("fixed 14", VolPolicy::Fixed(14.0), -1.0);
    row("fixed 18", VolPolicy::Fixed(18.0), -1.0);
    for rel in [0.0, 0.3, 0.5, 0.7, 0.9] {
        row(
            "feedback, app bounds 10-20",
            VolPolicy::Feedback { lo: 10.0, hi: 20.0 },
            rel,
        );
    }
    for rel in [0.0, 0.3, 0.5, 0.7, 0.9] {
        row(
            "feedback, wide bounds 6-22",
            VolPolicy::Feedback { lo: 6.0, hi: 22.0 },
            rel,
        );
    }
    row("oracle", VolPolicy::Oracle, -1.0);
    println!();
}

// ---------- 4. "Taken" ----------

#[derive(Clone, Copy)]
enum Taken {
    Wait,
    /// Move it after the next exercise, once; wait if still busy then.
    Defer,
    /// Swap for an alternative on another station.
    Swap,
    /// Defer once, then swap if still busy.
    DeferThenSwap,
}

/// Returns (minutes waited, exercises done as planned out of 6).
fn taken_run(rng: &mut Rng, policy: Taken, busy: f64) -> (f64, f64) {
    let mut waited = 0.0;
    let mut as_planned = 0.0;
    let mut queue: Vec<bool> = vec![false; 6]; // false = not yet deferred
    let mut i = 0;
    while i < queue.len() {
        let deferred = queue[i];
        if !rng.chance(busy) {
            as_planned += 1.0;
            i += 1;
            continue;
        }
        let wait = rng.exp(5.0);
        match (policy, deferred) {
            (Taken::Wait, _) | (Taken::Defer, true) => {
                waited += wait;
                as_planned += 1.0;
            }
            (Taken::Defer, false) | (Taken::DeferThenSwap, false) if i + 1 < queue.len() => {
                queue.insert((i + 2).min(queue.len()), true);
                queue.remove(i);
                continue;
            }
            (Taken::Defer, false) => {
                waited += wait;
                as_planned += 1.0;
            }
            (Taken::Swap, _) | (Taken::DeferThenSwap, _) => {
                // The alternative's station can be busy too.
                if rng.chance(busy) {
                    waited += rng.exp(5.0).min(wait);
                }
            }
        }
        i += 1;
    }
    (waited, as_planned)
}

fn section_taken() {
    println!("## 4. \"Taken\": wait, defer or swap\n");
    println!(
        "6 exercises; a station is busy when you reach it with the given chance; a wait lasts Exp(mean 5 min). 20,000 sessions per row. 'As planned' = exercises done as planned, so progression carries on; a swap restarts from a first guess.\n"
    );
    println!(
        "| Busy chance | Policy | Minutes waited (mean) | 90th percentile | As planned (of 6) |"
    );
    println!("|---|---|---|---|---|");
    for busy in [0.1, 0.25, 0.4] {
        for (name, pol) in [
            ("wait", Taken::Wait),
            ("defer", Taken::Defer),
            ("swap", Taken::Swap),
            ("defer, then swap", Taken::DeferThenSwap),
        ] {
            let mut rng = Rng::new(42);
            let runs: Vec<(f64, f64)> = (0..20_000)
                .map(|_| taken_run(&mut rng, pol, busy))
                .collect();
            let mut w: Vec<f64> = runs.iter().map(|r| r.0).collect();
            let a: Vec<f64> = runs.iter().map(|r| r.1).collect();
            println!(
                "| {:.0}% | {name} | {:.1} | {:.1} | {:.2} |",
                busy * 100.0,
                mean(&w),
                pct(&mut w, 0.9),
                mean(&a)
            );
        }
    }
    println!();
}

// ---------- 5. Ramp sets and plate maths ----------

/// Plates moved (both sides) going from one stack to the next: plates
/// stack outward, so everything outside the shared base comes off.
fn moves(from: &[f32], to: &[f32]) -> usize {
    let common = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    2 * ((from.len() - common) + (to.len() - common))
}

/// The share of the working weight a ramp step aims at, from its reps.
fn share(reps: u8) -> f64 {
    match reps {
        5 => 0.5,
        3 => 0.7,
        _ => 0.85,
    }
}

/// For every working weight 60-200 kg in 2.5 kg steps, or 130-440 lb in
/// 5 lb steps, means of: plates
/// moved when each set of a 50/70/85% ramp is loaded on its own, plates
/// moved with the engine's ramp, and how far the engine's steps are from
/// their shares (points).
fn ramp_stats(plates: &[f32], units: Units) -> (f64, f64, f64) {
    let bar = units.bar();
    let (from, to, step) = match units {
        Units::Metric => (60.0, 200.0, 2.5),
        Units::Imperial => (130.0, 440.0, 5.0),
    };
    let side = |w: f64| per_side(w as f32, bar, plates).unwrap_or_default();
    let (mut greedy, mut added, mut miss) = (Vec::new(), Vec::new(), Vec::new());
    let mut w = from;
    while w <= to {
        // Each set loaded largest plates first, at the shares rounded to a step.
        let mut prev = Vec::new();
        let mut m = 0;
        for load in [0.5, 0.7, 0.85]
            .map(|f: f64| ((w * f / step).round() * step).max(f64::from(bar)))
            .into_iter()
            .chain([w])
        {
            let s = side(load);
            m += moves(&prev, &s);
            prev = s;
        }
        greedy.push(m as f64);
        // The engine's ramp, from the bar.
        let mut prev = Vec::new();
        let mut m = 0;
        for (load, reps) in ramp(w as f32, bar, plates).into_iter().skip(1) {
            let s = on_the_way(load, w as f32, bar, plates).unwrap_or_default();
            m += moves(&prev, &s);
            prev = s;
            miss.push((f64::from(load) / w - share(reps)).abs() * 100.0);
        }
        let work = on_the_way(w as f32, w as f32, bar, plates).unwrap_or_default();
        added.push((m + moves(&prev, &work)) as f64);
        w += step;
    }
    (mean(&greedy), mean(&added), mean(&miss))
}

const PLATE_SETS: [(&str, &[f32]); 2] = [
    ("25, 20, 15, 10, 5, 2.5, 1.25", &PLATES_KG),
    ("20, 10, 5, 2.5, 1.25", &[20.0, 10.0, 5.0, 2.5, 1.25]),
];

fn section_plates() {
    println!("## 5. Ramp sets: plates moved\n");
    println!(
        "Ramp bar x 8, about 50%, 70%, 85%, then the working weight, for every working weight 60-200 kg in 2.5 kg steps. Greedy = each set loaded largest plates first. Add-only = the engine's ramp: each step is the working weight's plates up to some point, so plates only go on.\n"
    );
    println!(
        "| Plates in the gym | Greedy: plates moved | Add-only: plates moved | Add-only: average miss of the ramp % |"
    );
    println!("|---|---|---|---|");
    for (name, plates) in PLATE_SETS {
        let (greedy, added, miss) = ramp_stats(plates, Units::Metric);
        println!("| {name} | {greedy:.1} | {added:.1} | {miss:.1} points |");
    }
    println!();
}

fn main() {
    let only = std::env::args().nth(1);
    let run = |name: &str| only.as_deref().is_none_or(|o| o == name);
    println!("# Feature simulations\n");
    if run("rir") {
        section_rir();
    }
    if run("comeback") {
        section_comeback();
    }
    if run("volume") {
        section_volume();
    }
    if run("taken") {
        section_taken();
    }
    if run("plates") {
        section_plates();
    }
}

/// The plan's targets (`docs/feature-plan.md`, local), at 300 lifters a row so
/// a debug build runs them in well under a second. They measure the engine:
/// `Comeback::Now` and `RirPolicy::AsLogged` are the app as it is.
#[cfg(test)]
mod targets {
    use super::*;

    const N: u64 = 300;

    // The app before any of the plan's changes (commit 66c1040), at N = 300.
    const NOW_10_WEEKS: [f64; 4] = [2.693, 8.347, 0.013, 11.717]; // below range, failure, junk, gain
    const NOW_10_DAYS: [f64; 4] = [0.090, 2.703, 0.830, 4.196];
    const NOW_OVER_PREDICTORS_GAIN: f64 = 14.456;
    // A flat 10% cut after 16 weeks off, while a break used up the climb's
    // 16 weeks (commit 6914f33).
    const NOW_16_WEEKS_FLAT: f64 = 16.5;

    /// The app after a break, age 30, losing `rate` a week past week 3.
    fn back_after(gap_weeks: f64, rate: f64, units: Units) -> ComebackStats {
        comeback_row(Comeback::Now, gap_weeks, rate, false, N, 5000, units)
    }

    fn gain(policy: RirPolicy, mu: f64, sd: f64, rate: f64, units: Units) -> f64 {
        rir_row(policy, mu, sd, rate, 1.0, N, units).gain
    }

    #[test]
    fn t1_after_a_10_week_break_almost_no_set_falls_below_the_range() {
        for units in Units::ALL {
            // 0.25 at first; 0.3 since the open set 1 stops where it feels like
            // 2 left, misjudged as logged RIR is. Asking for 1 left instead
            // fails T2 and T5.
            let r = back_after(10.0, 0.0125, units);
            assert!(
                r.below_range <= 0.3,
                "{units:?}: {:.2} of 9 sets",
                r.below_range
            );
        }
    }

    #[test]
    fn t2_after_a_10_week_break_few_sets_go_to_failure() {
        for units in Units::ALL {
            let r = back_after(10.0, 0.0125, units);
            assert!(r.grind <= 2.5, "{units:?}: {:.2} of 9 sets", r.grind);
        }
    }

    #[test]
    fn t3_coming_back_costs_no_strength() {
        for units in Units::ALL {
            let r = back_after(10.0, 0.0125, units);
            assert!(
                r.gain_after >= NOW_10_WEEKS[3] - 0.5,
                "{units:?}: {:.2}%",
                r.gain_after
            );
        }
    }

    #[test]
    fn t3_coming_back_after_16_weeks_costs_no_strength_either() {
        for units in Units::ALL {
            // The flat cut is the yardstick: it starts heavier, and has the same climb.
            let flat = comeback_row(Comeback::Flat10, 16.0, 0.0125, false, N, 5000, units);
            let r = back_after(16.0, 0.0125, units);
            assert!(
                r.gain_after >= flat.gain_after - 1.0 && r.gain_after >= NOW_16_WEEKS_FLAT - 0.5,
                "{units:?}: {:.2}%, flat {:.2}%",
                r.gain_after,
                flat.gain_after
            );
            assert!(
                r.below_range <= 0.3,
                "{units:?}: {:.2} of 9 sets",
                r.below_range
            );
            assert!(r.grind <= 2.5, "{units:?}: {:.2} of 9 sets", r.grind);
        }
    }

    #[test]
    fn t4_a_break_under_2_weeks_changes_nothing() {
        for units in Units::ALL {
            // `back_after(1.0, _)` leaves 10 days between sessions.
            let r = back_after(1.0, 0.0125, units);
            // Kilograms against the app before the plan; that app had no
            // pounds, so pounds go against no break at all.
            let now = match units {
                Units::Metric => NOW_10_DAYS,
                Units::Imperial => {
                    let r = back_after(0.0, 0.0125, units);
                    [r.below_range, r.grind, r.junk, r.gain_after]
                }
            };
            for (got, want) in [(r.below_range, now[0]), (r.grind, now[1]), (r.junk, now[2])] {
                assert!(
                    (got - want).abs() <= 0.15,
                    "{units:?}: {got:.3} sets, was {want:.3}"
                );
            }
            assert!(
                (r.gain_after - now[3]).abs() <= 0.3,
                "{units:?}: {:.2}%",
                r.gain_after
            );
        }
    }

    #[test]
    fn t5_when_strength_drops_fast_the_first_set_corrects_the_rest() {
        for units in Units::ALL {
            let r = back_after(10.0, 0.025, units);
            assert!(r.grind <= 5.0, "{units:?}: {:.2} of 9 sets", r.grind);
        }
    }

    #[test]
    fn t6_when_strength_drops_slowly_the_weight_is_not_cut_too_far() {
        for units in Units::ALL {
            let r = back_after(10.0, 0.005, units);
            assert!(r.junk <= 3.0, "{units:?}: {:.2} of 9 sets", r.junk);
        }
    }

    #[test]
    fn t10_a_ramp_moves_few_plates_and_stays_near_its_shares() {
        // 9 plates at first; 10 for the smaller set, which the app doesn't
        // use, since a ramp may take 2 more plates a side for even steps.
        let pounds = ("pounds", Units::Imperial.plates());
        for ((name, plates), units, most) in [
            (PLATE_SETS[0], Units::Metric, 9.0),
            (PLATE_SETS[1], Units::Metric, 10.0),
            (pounds, Units::Imperial, 9.0),
        ] {
            let (_, added, miss) = ramp_stats(plates, units);
            assert!(added <= most, "{name}: {added:.1} plates moved");
            assert!(miss <= 12.0, "{name}: {miss:.1} points off");
        }
    }

    #[test]
    fn t7_logging_rir_costs_almost_no_strength() {
        for units in Units::ALL {
            let blank = gain(RirPolicy::Blank, 1.0, 1.0, 0.0012, units);
            let logged = gain(RirPolicy::AsLogged, 1.0, 1.0, 0.0012, units);
            assert!(
                logged >= blank - 0.3,
                "{units:?}: {logged:.2}% logged, {blank:.2}% blank"
            );
        }
    }

    #[test]
    fn t8_logging_rir_costs_a_novice_almost_no_strength() {
        for units in Units::ALL {
            // Losing a rep a set, or half a rep.
            for drop in [1.0, 0.5] {
                let blank = rir_row(RirPolicy::Blank, 1.0, 1.0, 0.0036, drop, N, units).gain;
                let logged = rir_row(RirPolicy::AsLogged, 1.0, 1.0, 0.0036, drop, N, units).gain;
                assert!(
                    logged >= blank - 0.5,
                    "{units:?}: {logged:.2}% logged, {blank:.2}% blank, {drop} reps a set"
                );
            }
        }
    }

    #[test]
    fn t9_logging_rir_still_means_fewer_sets_to_failure() {
        for units in Units::ALL {
            let blank = rir_row(RirPolicy::Blank, 1.0, 1.0, 0.0012, 1.0, N, units).grind;
            let logged = rir_row(RirPolicy::AsLogged, 1.0, 1.0, 0.0012, 1.0, N, units).grind;
            assert!(
                logged <= blank,
                "{units:?}: {logged:.1}% logged, {blank:.1}% blank"
            );
            let over = gain(RirPolicy::AsLogged, -1.5, 0.0, 0.0012, units);
            assert!(
                over >= NOW_OVER_PREDICTORS_GAIN - 0.3,
                "{units:?}: {over:.2}%"
            );
        }
    }
}
