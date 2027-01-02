//! Today: the next session, the readiness check, the workout in progress (full
//! screen, with the Tag showing the set to do or the rest left) and the
//! finish screen.

use crate::body_map::share_map;
use crate::coach::{Coach, Mode, REVIEW, configured};
use crate::exercise_sheet::ExerciseSheet;
use crate::fx::{self, Confetti, fmt_int, set_word};
use crate::icons::{Icon, Svg};
use crate::rest_alert::{RestAlerts, RestAlertsAsk};
use crate::sheet::Sheet;
use crate::{
    RestTimer, Tab, WorkoutOpen, fmt_clock, fmt_length, local_week, now_ms, scroll_to_top,
};
use engine::block::{DELOAD_ADVICE, deload_dose, deload_kg};
use engine::catalog::{Exercise, Load, alternatives, exercise};
use engine::cues::cues;
use engine::data::AppData;
use engine::log::{
    Feel, Readiness, SetKind, SetLog, WorkoutLog, e1rm, fmt_kg, last_sets, personal_records,
    sets_done, volume_kg,
};
use engine::plates::{on_the_way, per_side};
use engine::program::{PlannedExercise, Session, fmt_rest};
use engine::progression::{Step, next_target};
use engine::units::Units;
use engine::volume::{Volume, logged_volume, session_volume};
use engine::warmup::{Move, minutes, warm_up};
use leptos::{
    html::{Input, P},
    prelude::*,
};
use std::time::Duration;
use wasm_bindgen::JsCast;

/// What the last finished workout achieved, shown until dismissed.
#[derive(Clone)]
pub struct Summary {
    session_name: String,
    number: usize,
    minutes: i64,
    sets: usize,
    volume_kg: f32,
    records: Vec<(String, f32)>,
    /// Hard sets per muscle, for the map.
    muscles: Volume,
    /// The set behind the biggest new record: exercise, kg and reps.
    best: Option<(String, f32, u8)>,
}

/// "1st", "2nd", "3rd", "11th", "22nd".
fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// "Barbell, Bench", or "Bodyweight".
pub fn gear(ex: &Exercise) -> String {
    if ex.equipment.is_empty() {
        "Bodyweight".to_string()
    } else {
        ex.equipment
            .iter()
            .map(|q| q.name())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// "Week 3 of 6", "Deload week", or nothing for a plan without a block.
pub fn block_label(d: &AppData) -> Option<String> {
    d.block(local_week(now_ms())).map(|b| {
        if b.deload() {
            "Deload week".to_string()
        } else {
            format!("Week {} of {}", b.week, b.weeks)
        }
    })
}

/// The next target, lightened in a deload week as the workout will be.
pub fn target(pe: &PlannedExercise, d: &AppData, deload: bool) -> engine::progression::Target {
    let now = now_ms();
    let mut t = next_target(pe, &d.logs, &d.athlete(now), now);
    if deload {
        t.weight_kg = deload_kg(t.weight_kg, &pe.exercise_id, d.settings.units);
    }
    t
}

/// "3 × 9 · 60 kg" from the progression target, or "3 × 6–10" before any history.
fn preview_dose(pe: &PlannedExercise, d: &AppData, deload: bool) -> String {
    let t = target(pe, d, deload);
    match t.step {
        Step::Start => format!("{} × {}–{}", pe.sets, pe.rep_min, pe.rep_max),
        _ if t.weight_kg > 0.0 => format!(
            "{} × {} · {}",
            pe.sets,
            t.reps,
            d.settings.units.text(t.weight_kg)
        ),
        _ => format!("{} × {}", pe.sets, t.reps),
    }
}

/// The Tag's number for an exercise: "62.5 kg × 8", "12 reps", or "6–10 reps"
/// before any history. Returns the number, its unit, and the reps for loaded lifts.
fn headline(pe: &PlannedExercise, d: &AppData, deload: bool) -> (String, &'static str, Option<u8>) {
    let t = target(pe, d, deload);
    let units = d.settings.units;
    match t.step {
        Step::Start => (format!("{}–{}", pe.rep_min, pe.rep_max), "reps", None),
        _ if t.weight_kg > 0.0 => (units.fmt(t.weight_kg), units.weight(), Some(t.reps)),
        _ => (t.reps.to_string(), "reps", None),
    }
}

/// "62.5 kg × 8", or "8 reps" without a weight.
fn dose(kg: f32, reps: u8, units: Units) -> String {
    if kg > 0.0 {
        format!("{} × {reps}", units.text(kg))
    } else {
        format!("{reps} reps")
    }
}

fn total_sets(w: &WorkoutLog) -> usize {
    w.exercises.iter().map(|e| e.sets.len()).sum()
}

fn exercise_name(id: &str) -> &'static str {
    exercise(id).map_or("Unknown exercise", |e| e.name)
}

#[component]
pub fn WorkoutTab() -> impl IntoView {
    view! { <SessionPicker /> }
}

/// Sends a request to the coach and opens the Coach tab to show the answer.
/// Without an access code yet, the Coach tab asks for one first.
pub fn ask_coach(mode: Mode, text: &str) {
    let state = expect_context::<RwSignal<AppData>>();
    expect_context::<Coach>().ask(mode, text, state);
    // Straight to the chat, where the answer comes in.
    expect_context::<crate::coach_tab::CoachView>()
        .chat
        .set(true);
    expect_context::<RwSignal<Tab>>().set(Tab::Coach);
    scroll_to_top();
}

#[component]
fn SummaryCard(summary: Summary) -> impl IntoView {
    let slot = expect_context::<RwSignal<Option<Summary>>>();
    let units = expect_context::<RwSignal<AppData>>().with_untracked(|d| d.settings.units);
    let records = (!summary.records.is_empty()).then(|| {
        let items = summary
            .records
            .iter()
            .map(|(id, best)| {
                view! {
                    <li>
                        <Svg icon=Icon::Trophy />
                        <span>{exercise_name(id)}</span>
                        <span class="muted">{format!("est. max {} {}", units.fmt_whole(*best), units.weight())}</span>
                    </li>
                }
            })
            .collect_view();
        view! { <ul class="prs">{items}</ul> }
    });
    // The Tag prints the headline: the biggest new record, or what was lifted.
    let nth = format!(
        "{} · your {} workout",
        summary.session_name,
        ordinal(summary.number)
    );
    let volume = units.from_kg(summary.volume_kg).round() as i64;
    let (big, sub) = match &summary.best {
        Some((id, w, reps)) => (
            view! {
                {units.fmt(*w)}
                " "
                <small>{units.weight()}</small>
                <span class="tag-x">{format!(" × {reps}")}</span>
            }
            .into_any(),
            format!("{} · new record", exercise_name(id)),
        ),
        None if volume > 0 => (
            view! {
                {fmt_int(volume)}
                " "
                <small>{units.weight()}</small>
            }
            .into_any(),
            nth.clone(),
        ),
        None => (
            view! {
                {summary.sets}
                " "
                <small>{set_word(summary.sets)}</small>
            }
            .into_any(),
            nth.clone(),
        ),
    };
    // The rest on one line, leaving out what the Tag says and what is zero.
    let mut facts: Vec<String> = Vec::new();
    if summary.best.is_some() {
        facts.push(nth);
    }
    if summary.minutes > 0 {
        facts.push(format!("{} min", summary.minutes));
    }
    if !(summary.best.is_none() && volume == 0) {
        facts.push(match summary.sets {
            1 => "1 set".to_string(),
            n => format!("{n} sets"),
        });
    }
    if summary.best.is_some() && volume > 0 {
        facts.push(format!("{} {}", fmt_int(volume), units.weight()));
    }

    view! {
        <section class="summary fade-in" aria-live="polite">
            <div class="tag mapped">
                <h2>"Workout complete"</h2>
                <p class="tag-num">{big}</p>
                <p class="tag-sub">{sub}</p>
                {share_map(&summary.muscles)}
            </div>
            {(!facts.is_empty()).then(|| view! { <p class="summary-line">{facts.join(" · ")}</p> })}
            {records}
            {configured()
                .then(|| {
                    view! {
                        <button class="wide" on:click=move |_| ask_coach(Mode::Review, REVIEW)>
                            <Svg icon=Icon::Message />
                            "Ask the coach for a review"
                        </button>
                    }
                })}
            <button class="wide" on:click=move |_| slot.set(None)>
                "Done"
            </button>
        </section>
    }
}

#[component]
fn SessionPicker() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let sheet = expect_context::<ExerciseSheet>();
    let tab = expect_context::<RwSignal<Tab>>();
    let open = expect_context::<WorkoutOpen>();
    let summary = expect_context::<RwSignal<Option<Summary>>>();
    // The session waiting on the readiness check.
    let chosen = RwSignal::new(None::<usize>);
    let check = RwSignal::new(false);
    let sessions = move || {
        state.with(|d| {
            if let Some(w) = &d.active {
                return view! {
                    <section class="next">
                        <div class="tag">
                            <h2>{w.session_name.clone()}</h2>
                            <p class="tag-num">
                                {sets_done(w)}
                                " "
                                <small>{format!("of {} sets", total_sets(w))}</small>
                            </p>
                            <p class="tag-sub">"Workout in progress"</p>
                        </div>
                        <SetPips />
                        <button
                            class="primary wide"
                            on:click=move |_| {
                                open.0.set(true);
                                scroll_to_top();
                            }
                        >
                            "Resume workout"
                        </button>
                    </section>
                }
                .into_any();
            }

            if d.plan.is_none() {
                return view! {
                    <section class="card empty">
                        <span class="empty-ico">
                            <Svg icon=Icon::Calendar />
                        </span>
                        <p>"No plan yet. Make one in the Program tab."</p>
                        <button class="primary" on:click=move |_| tab.set(Tab::Program)>
                            "Make a plan"
                        </button>
                    </section>
                }
                .into_any();
            }
            let this_week = local_week(now_ms());
            // In a deload week the cards show the lighter session that will start.
            let deload = d.block(this_week).is_some_and(|b| b.deload());
            // The coach may have changed the rest of this week.
            let changed = d.week_plan_now(this_week).map(|w| w.sessions.len());
            // As planned: the exercise sheet adds the deload itself.
            let plain = d.sessions_now(this_week);
            let shown: Vec<Session> = plain
                .iter()
                .map(|s| Session {
                    name: s.name.clone(),
                    exercises: if deload {
                        s.exercises.iter().map(deload_dose).collect()
                    } else {
                        s.exercises.clone()
                    },
                })
                .collect();
            let (done, planned) = week_counts(d, this_week);
            let progress = match block_label(d) {
                Some(block) => format!("{done} of {planned} sessions done · {block}"),
                None => format!("{done} of {planned} sessions done"),
            };
            // Monday to Sunday: days trained filled, today outlined. The
            // line under it says the same in words for screen readers.
            let weekday = |ms: i64| {
                (js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64)).get_day() + 6) % 7
            };
            let trained: Vec<u32> = d
                .logs
                .iter()
                .filter(|w| local_week(w.started_ms) == this_week)
                .map(|w| weekday(w.started_ms))
                .collect();
            let today = weekday(now_ms());
            let days = ["M", "T", "W", "T", "F", "S", "S"]
                .into_iter()
                .enumerate()
                .map(|(i, letter)| {
                    let i = i as u32;
                    view! {
                        <li class:done=trained.contains(&i) class:today=i == today>
                            {letter}
                        </li>
                    }
                })
                .collect_view();
            let week = view! {
                <section class="week">
                    <ol class="days" aria-hidden="true">{days}</ol>
                    <p class="week-meta">{progress}</p>
                </section>
            };

            let note = changed.map(|left| {
                if left == 0 {
                    view! {
                        <section class="card week-changed">
                            <p>"That's this week's sessions done. Your usual plan comes back on Monday."</p>
                        </section>
                    }
                    .into_any()
                } else {
                    view! {
                        <section class="card week-changed">
                            <p>"The coach changed the rest of this week. Your usual plan comes back on Monday."</p>
                            <button class="small" on:click=move |_| state.update(|d| d.week_plan = None)>
                                "Use my usual plan"
                            </button>
                        </section>
                    }
                    .into_any()
                }
            });
            let next_index = if changed.is_some_and(|left| left > 0) {
                0
            } else {
                d.next_session.min(shown.len().saturating_sub(1))
            };
            let cards = shown
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    // Starting goes through the readiness check first.
                    let start = move |_| {
                        fx::unlock_sound();
                        chosen.set(Some(i));
                        check.set(true);
                    };
                    let sets: u32 = s.exercises.iter().map(|pe| u32::from(pe.sets)).sum();
                    let count = s.exercises.len();
                    // Each exercise opens its sheet.
                    let preview = s
                        .exercises
                        .iter()
                        .zip(&plain[i].exercises)
                        .map(|(pe, planned)| {
                            let ex = exercise(&pe.exercise_id);
                            let planned = planned.clone();
                            view! {
                                <li>
                                    <button
                                        class="ex-open"
                                        aria-haspopup="dialog"
                                        on:click=move |_| sheet.show(&planned.exercise_id, Some(planned.clone()))
                                    >
                                        <span class="ex-name">
                                            {ex.map_or("Unknown exercise", |e| e.name)}
                                            <small>{ex.map(|e| e.primary.name())}</small>
                                        </span>
                                        <span class="muted">{preview_dose(pe, d, deload)}</span>
                                        <Svg icon=Icon::ChevronRight />
                                    </button>
                                </li>
                            }
                        })
                        .collect_view();
                    if i != next_index {
                        return view! {
                            <section class="card session-row">
                                <div class="session-info">
                                    <h2>{s.name.clone()}</h2>
                                    <p class="muted">
                                        {format!("{} · {count} exercises · {sets} sets", fmt_length(s))}
                                    </p>
                                </div>
                                <button on:click=start>"Start"</button>
                                <details class="sess-ex">
                                    <summary>"Show exercises"</summary>
                                    <ul class="preview">{preview}</ul>
                                </details>
                            </section>
                        }
                        .into_any();
                    }
                    // The Tag leads with the session's first lift: the one to warm up for.
                    let tag = s.exercises.first().map(|pe| {
                        let (big, unit, reps) = headline(pe, d, deload);
                        view! {
                            <p class="tag-num">
                                {big}
                                " "
                                <small>{unit}</small>
                                {reps.map(|r| view! { <span class="tag-x">{format!(" × {r}")}</span> })}
                            </p>
                            <p class="tag-sub">{format!("{} · first lift", exercise_name(&pe.exercise_id))}</p>
                        }
                    });
                    view! {
                        <section class="next">
                            <div class="tag mapped">
                                <h2>{s.name.clone()}</h2>
                                {tag}
                                {share_map(&session_volume(s))}
                            </div>
                            <button class="primary wide" on:click=start>
                                "Start workout"
                            </button>
                            <div class="chips">
                                <span class="chip">
                                    <Svg icon=Icon::Clock />
                                    {fmt_length(s)}
                                </span>
                                <span class="chip">
                                    <Svg icon=Icon::Layers />
                                    {format!("{count} exercises")}
                                </span>
                                <span class="chip">
                                    <Svg icon=Icon::Dumbbell />
                                    {format!("{sets} sets")}
                                </span>
                            </div>
                            <ul class="preview">{preview}</ul>
                        </section>
                    }
                    .into_any()
                })
                .collect::<Vec<_>>();
            // The next session first, then the rest of the week in order.
            let mut cards = cards;
            let next = cards.remove(next_index);
            let others = (!cards.is_empty()).then(|| view! { <h2 class="list-head">"Other sessions"</h2> });
            view! {
                {week}
                {note}
                {next}
                {others}
                {cards}
            }
            .into_any()
        })
    };
    // Confetti sits outside the card: the card's fade-in transform would
    // otherwise pin the fixed-position confetti layer to the card.
    view! {
        {move || {
            summary
                .get()
                .map(|s| {
                    view! {
                        <Confetti />
                        <SummaryCard summary=s />
                    }
                })
        }}
        // One Tag per screen: the week and the next session wait until Done.
        <Show when=move || summary.with(Option::is_none)>{sessions}</Show>
        <Sheet open=check title="How do you feel?">
            <ReadinessCheck chosen check />
        </Sheet>
    }
}

/// Three taps before a session. Optional: starting without answers keeps the plan.
#[component]
fn ReadinessCheck(chosen: RwSignal<Option<usize>>, check: RwSignal<bool>) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let open = expect_context::<WorkoutOpen>();
    let timer = expect_context::<RestTimer>();
    let sleep = RwSignal::new(None::<Feel>);
    let energy = RwSignal::new(None::<Feel>);
    let soreness = RwSignal::new(None::<Feel>);
    // A deload week is already easy, so the answers change nothing then.
    let deload =
        state.with_untracked(|d| d.block(local_week(now_ms())).is_some_and(|b| b.deload()));
    let readiness = move || {
        Some(Readiness {
            sleep: sleep.get()?,
            energy: energy.get()?,
            soreness: soreness.get()?,
        })
    };
    let question =
        move |label: &'static str, answer: RwSignal<Option<Feel>>, words: [&'static str; 3]| {
            let choices = [Feel::Poor, Feel::Okay, Feel::Good]
                .into_iter()
                .zip(words)
                .map(|(feel, word)| {
                    view! {
                        <button
                            type="button"
                            aria-pressed=move || (answer.get() == Some(feel)).to_string()
                            on:click=move |_| answer.set(Some(feel))
                        >
                            {word}
                        </button>
                    }
                })
                .collect_view();
            view! {
                <fieldset class="feel">
                    <legend>{label}</legend>
                    <div class="seg">{choices}</div>
                </fieldset>
            }
        };
    let go = move |_| {
        let Some(i) = chosen.get_untracked() else {
            return;
        };
        let r = readiness();
        state.update(|d| d.start_workout(i, now_ms(), local_week(now_ms()), r));
        timer.stop();
        check.set(false);
        open.0.set(true);
        scroll_to_top();
    };
    view! {
        <p class="muted">
            {if deload {
                DELOAD_ADVICE
            } else {
                "Optional. If two answers are poor, today takes one set off each exercise and keeps the weights."
            }}
        </p>
        {question("Sleep", sleep, ["Poor", "Okay", "Good"])}
        {question("Energy", energy, ["Low", "Okay", "High"])}
        {question("Soreness", soreness, ["Very sore", "A bit", "Fresh"])}
        <p class="advice" aria-live="polite">
            {move || readiness().filter(|_| !deload).and_then(|r| r.advice())}
        </p>
        <button class="primary wide" on:click=go>
            "Start workout"
        </button>
    }
}

/// Which set or exercise the option sheets are open for.
#[derive(Clone, Copy)]
struct Menus {
    set: RwSignal<Option<(usize, usize)>>,
    set_open: RwSignal<bool>,
    exercise: RwSignal<Option<usize>>,
    exercise_open: RwSignal<bool>,
}

/// What the user opened by hand. `ex` is the exercise chosen by tapping it
/// or ticking one of its sets, `None` to follow the session order; `warm`
/// is the warm-up, reopened by tapping it.
#[derive(Clone, Copy)]
struct Focus {
    ex: RwSignal<Option<usize>>,
    warm: RwSignal<bool>,
}

#[component]
pub fn ActiveWorkout() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let timer = expect_context::<RestTimer>();
    let summary = expect_context::<RwSignal<Option<Summary>>>();
    let open = expect_context::<WorkoutOpen>();
    let tab = expect_context::<RwSignal<Tab>>();
    let menus = Menus {
        set: RwSignal::new(None),
        set_open: RwSignal::new(false),
        exercise: RwSignal::new(None),
        exercise_open: RwSignal::new(false),
    };
    provide_context(menus);
    let focus = Focus {
        ex: RwSignal::new(None),
        warm: RwSignal::new(false),
    };
    provide_context(focus);
    // Rebuild the cards only when exercises or set counts change, never while
    // typing: rebuilding an input would close the phone keyboard.
    let shape = Memo::new(move |_| {
        state.with(|d| {
            d.active
                .as_ref()
                .map(|w| {
                    w.exercises
                        .iter()
                        .map(|e| (e.planned.exercise_id.clone(), e.sets.len()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    });
    // Completed sets and all sets.
    let progress = Memo::new(move |_| {
        state.with(|d| {
            d.active
                .as_ref()
                .map_or((0, 0), |w| (sets_done(w), total_sets(w)))
        })
    });
    // The set to do next: the first one not ticked in the chosen exercise,
    // otherwise the first one not ticked in session order.
    let next_set = Memo::new(move |_| {
        let chosen = focus.ex.get();
        state.with(|d| {
            let w = d.active.as_ref()?;
            let undone = |ei: usize| {
                w.exercises
                    .get(ei)
                    .and_then(|e| e.sets.iter().position(|s| !s.done))
                    .map(|si| (ei, si))
            };
            chosen
                .and_then(undone)
                .or_else(|| (0..w.exercises.len()).find_map(undone))
        })
    });
    // The warm-up is open when chosen, and at the start until it's done or
    // a set is ticked.
    let warm_open = Memo::new(move |_| {
        focus.warm.get()
            || (focus.ex.get().is_none()
                && state.with(|d| {
                    d.active
                        .as_ref()
                        .is_some_and(|w| !w.warmed_up && sets_done(w) == 0)
                }))
    });
    let warm_moves =
        Memo::new(move |_| shape.with(|s| warm_up(s.iter().map(|(id, _)| id.as_str()))));
    let warm_note = Memo::new(move |_| {
        warm_open
            .get()
            .then(|| format!("Warm up first: about {} min.", minutes(&warm_moves.get())))
    });
    // Otherwise one exercise is open: the chosen one, even when finished, so
    // a done set can be corrected; otherwise the one the next set belongs to.
    let open_ex = Memo::new(move |_| {
        if warm_open.get() {
            return None;
        }
        focus.ex.get().or_else(|| next_set.get().map(|(ei, _)| ei))
    });
    // Bring the open exercise into view under the Tag whenever it changes,
    // and on resuming the workout; the warm-up when it's reopened.
    Effect::new(move |_| {
        let Some(ei) = open_ex.get() else { return };
        request_animation_frame(move || scroll_to(&format!("ex-{ei}")));
    });
    Effect::new(move |was_open: Option<bool>| {
        let open = warm_open.get();
        if open && was_open == Some(false) {
            request_animation_frame(|| scroll_to("warm-up"));
        }
        open
    });
    let title = move || {
        state.with(|d| {
            d.active
                .as_ref()
                .map(|w| w.session_name.clone())
                .unwrap_or_default()
        })
    };
    let advice = state.with_untracked(|d| {
        let w = d.active.as_ref()?;
        if w.deload {
            Some(DELOAD_ADVICE)
        } else {
            w.readiness.and_then(|r| r.advice())
        }
    });
    let started = state.with_untracked(|d| d.active.as_ref().map_or(now_ms(), |w| w.started_ms));
    let clock = RwSignal::new(now_ms());
    let ticking =
        set_interval_with_handle(move || clock.set(now_ms()), Duration::from_secs(1)).ok();
    on_cleanup(move || {
        if let Some(handle) = ticking {
            handle.clear();
        }
    });
    let elapsed = move || {
        let s = ((clock.get() - started) / 1000).max(0);
        if s >= 3600 {
            format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
        } else {
            fmt_clock(s)
        }
    };
    let all_done = move || {
        let (done, total) = progress.get();
        total > 0 && done == total
    };

    let confirm_discard = RwSignal::new(false);
    let finish = move |_| {
        let ended = now_ms();
        let before = state.with_untracked(|d| d.logs.len());
        state.update(|d| d.finish_workout(ended));
        timer.stop();
        let result = state.with_untracked(|d| {
            let (saved, history) = d.logs.split_last()?;
            (d.logs.len() > before).then(|| Summary {
                session_name: saved.session_name.clone(),
                number: d.logs.len(),
                minutes: saved.minutes().unwrap_or(0),
                sets: sets_done(saved),
                volume_kg: volume_kg(saved),
                muscles: logged_volume(std::slice::from_ref(saved), 0),
                best: personal_records(history, saved)
                    .iter()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .and_then(|(id, _)| {
                        let e = saved
                            .exercises
                            .iter()
                            .find(|e| &e.planned.exercise_id == id)?;
                        let set = e
                            .sets
                            .iter()
                            .filter(|s| s.done && s.counts())
                            .max_by(|a, b| e1rm(a).total_cmp(&e1rm(b)))?;
                        Some((id.clone(), set.weight_kg, set.reps))
                    }),
                records: personal_records(history, saved),
            })
        });
        summary.set(result);
        tab.set(Tab::Today);
        scroll_to_top();
    };
    let discard = move |_| {
        state.update(|d| d.active = None);
        timer.stop();
    };
    let minimise = move |_| {
        open.0.set(false);
        scroll_to_top();
    };

    view! {
        <main class="workout">
            <div class="wk-sticky">
                <header class="wk-top">
                    <button class="icon-btn" aria-label="Minimise workout" on:click=minimise>
                        <Svg icon=Icon::ChevronDown />
                    </button>
                    <h2 class="page">{title}</h2>
                    <span class="wk-time" role="timer" aria-label="Time">
                        {elapsed}
                    </span>
                </header>
                <WorkoutTag next_set warm_note />
                <div
                    class="wk-bar"
                    role="progressbar"
                    aria-label="Sets done"
                    aria-valuemin="0"
                    aria-valuemax=move || progress.get().1
                    aria-valuenow=move || progress.get().0
                    aria-valuetext=move || {
                        let (done, total) = progress.get();
                        format!("{done} of {total} sets")
                    }
                >
                    <SetPips />
                </div>
            </div>
            {advice.map(|a| view! { <p class="advice">{a}</p> })}
            <RestAlertsAsk />
            <div class="ex-list">
                <WarmUpCard warm_open moves=warm_moves />
                {move || {
                    shape
                        .get()
                        .into_iter()
                        .enumerate()
                        .map(|(ei, (_, n))| view! { <ExerciseCard ei n open_ex /> })
                        .collect_view()
                }}
            </div>
            <div class="actions">
                <button class="primary" class:shimmer=all_done on:click=finish>
                    "Finish workout"
                </button>
                <Show
                    when=move || confirm_discard.get()
                    fallback=move || view! { <button on:click=move |_| confirm_discard.set(true)>"Discard"</button> }
                >
                    <button class="danger" on:click=discard>
                        "Tap again to discard"
                    </button>
                </Show>
            </div>
            <Sheet open=menus.set_open title="Set type">
                <SetMenu />
            </Sheet>
            <Sheet open=menus.exercise_open title="Exercise options">
                <ExerciseMenu />
            </Sheet>
        </main>
    }
}

/// One pip a set, grouped by exercise, filled once the set is ticked.
#[component]
fn SetPips() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let sets = Memo::new(move |_| {
        state.with(|d| {
            d.active.as_ref().map_or_else(Vec::new, |w| {
                w.exercises
                    .iter()
                    .map(|e| e.sets.iter().map(|s| s.done).collect::<Vec<_>>())
                    .collect()
            })
        })
    });
    move || {
        let groups = sets
            .get()
            .into_iter()
            .filter(|g| !g.is_empty())
            .map(|g| {
                let pips = g
                    .iter()
                    .map(|&done| view! { <i class:done=done></i> })
                    .collect_view();
                view! { <span style:flex-grow=g.len().to_string()>{pips}</span> }
            })
            .collect_view();
        view! { <span class="pips" aria-hidden="true">{groups}</span> }
    }
}

/// What the Tag shows during a workout.
#[derive(Clone, Copy, PartialEq)]
enum Shows {
    /// The next set's target.
    Set,
    /// Seconds of rest left.
    Rest(i64),
    /// The rest just ended.
    Go,
    /// Every set is ticked.
    Done,
}

/// The workout's Tag: the set to do, the rest countdown, then GO. Its number
/// rolls into place each time it changes to something new.
#[component]
fn WorkoutTag(
    next_set: Memo<Option<(usize, usize)>>,
    /// Replaces the reason while the warm-up is open.
    warm_note: Memo<Option<String>>,
) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let units = state.with_untracked(|d| d.settings.units);
    let timer = expect_context::<RestTimer>();
    // Exercise, "Set 2 of 3" (with its type), weight and reps of the next set.
    let target = Memo::new(move |_| {
        let (ei, si) = next_set.get()?;
        state.with(|d| {
            let e = d.active.as_ref()?.exercises.get(ei)?;
            let s = e.sets.get(si)?;
            // Warm-ups and the sets after them are counted apart, as the
            // rows number them: "Warm-up 2 of 3", then "Set 1 of 3".
            let warm = s.kind == SetKind::Warmup;
            let alike = |x: &&SetLog| (x.kind == SetKind::Warmup) == warm;
            let n = e.sets[..=si].iter().filter(alike).count();
            let of = e.sets.iter().filter(alike).count();
            let mut label = if warm {
                format!("Warm-up {n} of {of}")
            } else {
                format!("Set {n} of {of}")
            };
            if !s.kind.is_normal() && !warm {
                label = format!("{label} · {}", s.kind.name());
            }
            Some((
                exercise_name(&e.planned.exercise_id),
                label,
                s.weight_kg,
                s.reps,
            ))
        })
    });
    // Each exercise's target (none in a deload) and why, worked out once per
    // change of exercises: the history behind it doesn't change during a
    // workout.
    let ids = Memo::new(move |_| {
        state.with(|d| {
            d.active.as_ref().map_or_else(Vec::new, |w| {
                w.exercises
                    .iter()
                    .map(|e| e.planned.exercise_id.clone())
                    .collect::<Vec<_>>()
            })
        })
    });
    let targets = Memo::new(move |_| {
        ids.track();
        state.with_untracked(|d| {
            d.active.as_ref().map_or_else(Vec::new, |w| {
                w.exercises
                    .iter()
                    .map(|e| {
                        if w.deload {
                            (None, "Deload week: lighter, so fatigue drops.".to_string())
                        } else {
                            let t = next_target(
                                &e.planned,
                                &d.logs,
                                &d.athlete(w.started_ms),
                                w.started_ms,
                            );
                            let why = t.reason(&e.planned, d.settings.units);
                            (Some(t), why)
                        }
                    })
                    .collect::<Vec<_>>()
            })
        })
    });
    let why = move || {
        let (ei, _) = next_set.get()?;
        targets.with(|r| r.get(ei).map(|t| t.1.clone()))
    };
    // The next set's exercise, with its target.
    let next_exercise = move || {
        let (ei, _) = next_set.get()?;
        let t = targets.with(|r| r.get(ei).and_then(|t| t.0.clone()))?;
        Some((ei, t))
    };
    // What a warm-up set warms up for: the exercise's first working set.
    let ramp_note = move || {
        let (ei, si) = next_set.get()?;
        state.with(|d| {
            let e = d.active.as_ref()?.exercises.get(ei)?;
            (e.sets.get(si)?.kind == SetKind::Warmup).then_some(())?;
            let w = e.sets.iter().find(|s| s.working())?;
            Some(format!(
                "Warming up for {}.",
                dose(w.weight_kg, w.reps, units)
            ))
        })
    };
    // How far to take an open set 1, while it's still to do.
    let open_note = move || {
        let (ei, t) = next_exercise()?;
        state.with(|d| d.active.as_ref()?.exercises.get(ei)?.open_set_note(&t))
    };
    // What an open set 1 showed, offered for the sets after it until one is done.
    let offer = Memo::new(move |_| {
        let (ei, t) = next_exercise()?;
        state.with(|d| {
            d.active
                .as_ref()?
                .exercises
                .get(ei)?
                .first_set_offer(&t, d.settings.units)
        })
    });
    let use_offer = move |_| {
        let (Some((ei, _)), Some(o)) = (next_set.get_untracked(), offer.get_untracked()) else {
            return;
        };
        state.update(|d| {
            if let Some(e) = d.active.as_mut().and_then(|w| w.exercises.get_mut(ei)) {
                e.use_weight(o.weight_kg);
            }
        });
    };
    let shows = Memo::new(move |_| match timer.left_ms() {
        Some(ms) if ms > 0.0 => Shows::Rest((ms / 1000.0).ceil() as i64),
        Some(_) => Shows::Go,
        None if target.with(Option::is_some) => Shows::Set,
        None => Shows::Done,
    });
    let heading = move || match shows.get() {
        Shows::Set => target.get().map_or("", |t| t.0).to_string(),
        Shows::Rest(_) => "Rest".to_string(),
        Shows::Go => "Rest over".to_string(),
        Shows::Done => "All sets logged".to_string(),
    };
    let next_line = move || {
        target.get().map(|(name, label, kg, reps)| {
            format!(
                "{name}, {} · {}",
                label.to_lowercase(),
                dose(kg, reps, units)
            )
        })
    };
    let big = move || match shows.get() {
        Shows::Rest(s) => view! { {fmt_clock(s)} }.into_any(),
        Shows::Go => view! { "GO" }.into_any(),
        Shows::Done => {
            let done = state.with(|d| d.active.as_ref().map_or(0, sets_done));
            view! {
                {done}
                " "
                <small>{set_word(done)}</small>
            }
            .into_any()
        }
        Shows::Set => match target.get() {
            Some((_, _, kg, reps)) if kg > 0.0 => view! {
                {units.fmt(kg)}
                " "
                <small>{units.weight()}</small>
                <span class="tag-x">{format!(" × {reps}")}</span>
            }
            .into_any(),
            Some((_, _, _, reps)) => view! {
                {reps}
                " "
                <small>"reps"</small>
            }
            .into_any(),
            None => ().into_any(),
        },
    };
    // The rest alert and Android panel say the next set as the Tag does.
    let alerts = expect_context::<RestAlerts>();
    Effect::new(move |_| {
        let line = next_line();
        if alerts.line.with_untracked(|l| *l != line) {
            alerts.line.set(line);
        }
    });
    // A new or changed rest sets the alert for its end.
    Effect::new(move |_| {
        if let Some(end) = timer.end_ms.get() {
            alerts.rest_set(end, untrack(next_line));
        }
    });
    let sub = move || match shows.get() {
        Shows::Set => target.get().map(|t| t.1).unwrap_or_default(),
        Shows::Rest(_) => {
            next_line().map_or_else(|| "Last set done".to_string(), |n| format!("Next: {n}"))
        }
        Shows::Go => next_line().unwrap_or_else(|| "Finish when you're ready.".to_string()),
        Shows::Done => "Finish when you're ready.".to_string(),
    };
    // Said once per change, not every second of the countdown.
    let announce = Memo::new(move |_| match shows.get() {
        Shows::Set | Shows::Rest(_) => offer
            .get()
            .map(|o| format!("{} Use {} for the rest?", o.why, units.text(o.weight_kg)))
            .unwrap_or_default(),
        Shows::Go => format!("Rest over. {}", next_line().unwrap_or_default()),
        Shows::Done => "All sets logged.".to_string(),
    });

    let num = NodeRef::<P>::new();
    let roll_key = Memo::new(move |_| {
        let mode = match shows.get() {
            Shows::Set => 0,
            Shows::Rest(_) => 1,
            Shows::Go => 2,
            Shows::Done => 3,
        };
        (mode, next_set.get())
    });
    Effect::new(move |prev: Option<(u8, Option<(usize, usize)>)>| {
        let key = roll_key.get();
        if prev.is_some_and(|p| p != key)
            && let Some(el) = num.get_untracked()
        {
            fx::roll(&el);
        }
        key
    });

    let resting = move || matches!(shows.get(), Shows::Rest(_));
    view! {
        <section
            class="tag wk-tag"
            class:go=move || shows.get() == Shows::Go
            // The rest left, as a level behind the number that drains away.
            style=move || format!("--left:{:.4}", timer.fraction())
            aria-label="Now"
        >
            <h2>{heading}</h2>
            <p class="tag-num" node_ref=num>
                {big}
            </p>
            <p class="tag-sub">{sub}</p>
            // One fixed-height row, so the Tag never changes size and the
            // list under it never jumps: what set 1 showed, even while
            // resting, so the plates can change; else the reason on a set,
            // the rest controls while resting.
            <div class="tag-row">
                <Show
                    when=move || offer.with(Option::is_some)
                    fallback=move || {
                        view! {
                            <Show
                                when=resting
                                fallback=move || {
                                    view! {
                                        <p class="tag-why">
                                            {move || {
                                                warm_note
                                                    .get()
                                                    .or_else(|| {
                                                        (shows.get() != Shows::Done)
                                                            .then(|| ramp_note().or_else(|| open_note().map(str::to_string)).or_else(why))
                                                            .flatten()
                                                    })
                                            }}
                                        </p>
                                    }
                                }
                            >
                                <div class="tag-actions">
                                    <button on:click=move |_| timer.adjust(-15)>
                                        "−15 s"
                                    </button>
                                    <button on:click=move |_| timer.adjust(15)>
                                        "+15 s"
                                    </button>
                                    <button on:click=move |_| timer.stop()>"Skip rest"</button>
                                </div>
                            </Show>
                        }
                    }
                >
                    <div class="tag-offer">
                        <p class="tag-why">{move || offer.get().map(|o| o.why)}</p>
                        <button on:click=use_offer>
                            {move || offer.get().map(|o| format!("Use {}", units.text(o.weight_kg)))}
                        </button>
                    </div>
                </Show>
            </div>
            <p class="sr-only" aria-live="polite">
                {move || announce.get()}
            </p>
        </section>
    }
}

/// Scrolls a card to just under the sticky Tag.
fn scroll_to(id: &str) {
    let doc = document();
    let (Some(card), Some(sticky)) = (
        doc.get_element_by_id(id),
        doc.query_selector(".wk-sticky").ok().flatten(),
    ) else {
        return;
    };
    let top = card.get_bounding_client_rect().top() + window().scroll_y().unwrap_or(0.0)
        - sticky.get_bounding_client_rect().height()
        - 8.0;
    let options = web_sys::ScrollToOptions::new();
    options.set_top(top.max(0.0));
    options.set_behavior(if fx::reduced_motion() {
        web_sys::ScrollBehavior::Instant
    } else {
        web_sys::ScrollBehavior::Smooth
    });
    window().scroll_to_with_scroll_to_options(&options);
}

/// The folded line for an exercise: "3 sets · 62.5 kg × 10" (the heaviest
/// done) once finished, "1 of 3 · next 62.5 kg × 10" part way, or the plan.
fn folded_summary(e: &engine::log::ExerciseLog, units: Units) -> (String, bool) {
    let total = e.sets.len();
    let done: Vec<&SetLog> = e.sets.iter().filter(|s| s.done).collect();
    let dose_of = |s: &SetLog| {
        if s.reps == 0 && s.weight_kg <= 0.0 {
            format!("{}–{} reps", e.planned.rep_min, e.planned.rep_max)
        } else {
            dose(s.weight_kg, s.reps, units)
        }
    };
    if total > 0 && done.len() == total {
        let best = done.iter().max_by(|a, b| {
            a.weight_kg
                .total_cmp(&b.weight_kg)
                .then(a.reps.cmp(&b.reps))
        });
        let sets = if total == 1 {
            "1 set".to_string()
        } else {
            format!("{total} sets")
        };
        let text = best.map_or(sets.clone(), |s| format!("{sets} · {}", dose_of(s)));
        return (text, true);
    }
    let next = e
        .sets
        .iter()
        .find(|s| !s.done)
        .map(dose_of)
        .unwrap_or_default();
    if done.is_empty() {
        let sets = if total == 1 {
            "1 set".to_string()
        } else {
            format!("{total} sets")
        };
        (format!("{sets} · {next}"), false)
    } else {
        (format!("{} of {total} · next {next}", done.len()), false)
    }
}

/// One exercise. Only the open one shows its sets; the others fold to a line
/// that opens them when tapped.
#[component]
fn ExerciseCard(ei: usize, n: usize, open_ex: Memo<Option<usize>>) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let focus = expect_context::<Focus>();
    let is_open = Memo::new(move |_| open_ex.get() == Some(ei));
    let name = state.with_untracked(|d| {
        d.active
            .as_ref()
            .and_then(|w| w.exercises.get(ei))
            .map_or("Unknown exercise", |e| {
                exercise_name(&e.planned.exercise_id)
            })
    });
    let folded = Memo::new(move |_| {
        state.with(|d| {
            d.active
                .as_ref()
                .and_then(|w| w.exercises.get(ei))
                .map(|e| folded_summary(e, d.settings.units))
                .unwrap_or_default()
        })
    });
    let complete = move || folded.with(|f| f.1);
    view! {
        <section
            class="card ex-card"
            id=format!("ex-{ei}")
            class:current=is_open
            class:folded=move || !is_open.get()
            class:complete=complete
        >
            {move || {
                if is_open.get() {
                    view! { <OpenExercise ei n /> }.into_any()
                } else {
                    view! {
                        <div class="ex-line-text">
                            <h3>{name}</h3>
                            <span class="ex-line-sum">{move || folded.get().0}</span>
                        </div>
                        <Show when=complete>
                            <span class="ex-line-done" aria-hidden="true">
                                <Svg icon=Icon::Check />
                            </span>
                        </Show>
                        <button
                            class="ex-line"
                            aria-label=move || {
                                let (text, done) = folded.get();
                                format!("{name}: {text}{}", if done { ", done" } else { "" })
                            }
                            on:click=move |_| {
                                focus.warm.set(false);
                                focus.ex.set(Some(ei));
                            }
                        ></button>
                    }
                    .into_any()
                }
            }}
        </section>
    }
}

/// The open exercise: its sets, one form cue, and why these numbers.
#[component]
fn OpenExercise(ei: usize, n: usize) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let units = state.with_untracked(|d| d.settings.units);
    let menus = expect_context::<Menus>();
    let focus = expect_context::<Focus>();
    let sheet = expect_context::<ExerciseSheet>();
    let (planned, previous, first_time) = state.with_untracked(|d| {
        let planned = d
            .active
            .as_ref()
            .and_then(|w| w.exercises.get(ei))
            .map(|e| e.planned.clone());
        // Last time's sets, warm-ups against warm-ups and the rest against
        // the rest, so a ramp doesn't shift them.
        let now = d
            .active
            .as_ref()
            .and_then(|w| w.exercises.get(ei))
            .map_or(&[][..], |e| e.sets.as_slice());
        let previous = planned
            .as_ref()
            .and_then(|p| last_sets(&d.logs, &p.exercise_id))
            .map(|last| {
                let warm = |s: &SetLog| s.kind == SetKind::Warmup;
                now.iter()
                    .enumerate()
                    .map(|(si, s)| {
                        let nth = now[..si].iter().filter(|x| warm(x) == warm(s)).count();
                        last.iter()
                            .filter(|x| warm(x) == warm(s))
                            .nth(nth)
                            .map(|s| {
                                if s.weight_kg > 0.0 {
                                    format!("{} × {}", units.fmt(s.weight_kg), s.reps)
                                } else {
                                    format!("{} reps", s.reps)
                                }
                            })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let first_time = planned.as_ref().is_some_and(|p| {
            let now = now_ms();
            next_target(p, &d.logs, &d.athlete(now), now)
                .step
                .first_time()
        });
        (planned, previous, first_time)
    });
    let Some(planned) = planned else {
        return ().into_any();
    };

    let ex = exercise(&planned.exercise_id);
    let name = ex.map_or("Unknown exercise", |e| e.name);
    let muscle = ex.map(|e| view! { <span class="ex-muscle">{e.primary.name()}</span> });
    // What the weight means: per dumbbell, bar included, or the stack.
    let load = ex
        .and_then(|e| e.load().note())
        .map(|n| view! { <p class="load-note">{n}</p> });
    let why = format!(
        "{} {} of {}–{} reps. Stop each set with {}–{} reps left, meaning you could still have done that many more. Rest {} between sets.",
        planned.sets,
        set_word(planned.sets.into()),
        planned.rep_min,
        planned.rep_max,
        planned.rir_min,
        planned.rir_max,
        fmt_rest(planned.rest_s)
    );
    let how = cues(&planned.exercise_id);
    // A lift never done before shows every cue; after that, the first one.
    let cue = if first_time {
        (!how.is_empty()).then(|| {
            let items = how.iter().map(|c| view! { <li>{*c}</li> }).collect_view();
            view! { <ul class="cue-list">{items}</ul> }.into_any()
        })
    } else {
        how.first()
            .map(|c| view! { <p class="cue">{*c}</p> }.into_any())
    };
    let rep_hint = format!("{}–{}", planned.rep_min, planned.rep_max);
    let rir_hint = format!("{}–{}", planned.rir_min, planned.rir_max);
    let rest_s = planned.rest_s;
    let how_id = planned.exercise_id.clone();
    let count = Memo::new(move |_| {
        state.with(|d| {
            d.active
                .as_ref()
                .and_then(|w| w.exercises.get(ei))
                .map_or((0, 0), |e| {
                    (e.sets.iter().filter(|s| s.done).count(), e.sets.len())
                })
        })
    });
    let note = move || {
        state.with(|d| {
            d.active
                .as_ref()
                .and_then(|w| w.exercises.get(ei))
                .map(|e| e.note.clone())
                .filter(|n| !n.is_empty())
        })
    };
    let add_set = move |_| {
        state.update(|d| {
            if let Some(w) = d.active.as_mut() {
                w.add_set(ei);
            }
        })
    };
    // "Later": the station is taken, so this exercise waits behind the next
    // one with a set still to do, and that one opens.
    let has_later = Memo::new(move |_| {
        state.with(|d| d.active.as_ref().and_then(|w| w.next_to_do(ei)).is_some())
    });
    let later = move |_| {
        let mut next = None;
        state.update(|d| next = d.active.as_mut().and_then(|w| w.later(ei)));
        if next.is_some() {
            focus.ex.set(next);
        }
    };

    view! {
        <div class="ex-head">
            <div class="ex-title">
                <h3>
                    <button
                        class="ex-name-btn"
                        aria-haspopup="dialog"
                        on:click={
                            let id = how_id.clone();
                            move |_| sheet.show(&id, None)
                        }
                    >
                        {name}
                    </button>
                </h3>
                {muscle}
            </div>
            <span class="count">
                {move || {
                    let (done, total) = count.get();
                    format!("{done}/{total}")
                }}
            </span>
            <button
                class="icon-btn"
                aria-label=format!("Options for {name}")
                aria-haspopup="dialog"
                on:click=move |_| {
                    menus.exercise.set(Some(ei));
                    menus.exercise_open.set(true);
                }
            >
                <Svg icon=Icon::More />
            </button>
        </div>
        {move || note().map(|n| view! { <p class="ex-note">{n}</p> })}
        <div class="ex-help">
            {cue}
            <button
                class="link"
                aria-haspopup="dialog"
                on:click=move |_| sheet.show(&how_id, None)
            >
                "How to do it"
            </button>
        </div>
        {load}
        <div class="set head">
            <span>"Set"</span>
            <span>"Previous"</span>
            <span>{units.weight()}</span>
            <span>"Reps"</span>
            <span>"Left"</span>
            <span></span>
        </div>
        {(0..n)
            .map(|si| {
                let prev = previous.get(si).cloned().flatten();
                view! { <SetRow ei si rest_s prev rep_hint=rep_hint.clone() rir_hint=rir_hint.clone() /> }
            })
            .collect_view()}
        <div class="ex-foot">
            <button class="small" on:click=add_set>
                "+ Add set"
            </button>
            <Show when=move || has_later.get()>
                <button class="small" on:click=later>
                    "Later"
                </button>
            </Show>
            <details class="why">
                <summary>"Why these numbers?"</summary>
                <p>{why}</p>
            </details>
        </div>
    }
    .into_any()
}

/// The general warm-up, first in the list: open at the start, then folded
/// to a line once it's done or a set is ticked.
#[component]
fn WarmUpCard(warm_open: Memo<bool>, moves: Memo<Vec<&'static Move>>) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let sheet = expect_context::<ExerciseSheet>();
    let focus = expect_context::<Focus>();
    let done = Memo::new(move |_| state.with(|d| d.active.as_ref().is_some_and(|w| w.warmed_up)));
    let length = move || format!("about {} min", minutes(&moves.get()));
    let finish = move |_| {
        state.update(|d| {
            if let Some(w) = d.active.as_mut() {
                w.warmed_up = true;
            }
        });
        focus.warm.set(false);
        focus.ex.set(None);
    };
    let open_view = move || {
        let rows = moves
            .get()
            .into_iter()
            .map(|m| {
                view! {
                    <li>
                        <button
                            class="warm-move"
                            aria-haspopup="dialog"
                            on:click=move |_| sheet.show(m.id, None)
                        >
                            <span class="warm-name">{m.name}</span>
                            " "
                            <span class="warm-dose">{m.dose}</span>
                            <span class="sr-only">", how to do it"</span>
                        </button>
                    </li>
                }
            })
            .collect_view();
        view! {
            <div class="ex-head">
                <div class="ex-title">
                    <h3>"Warm-up"</h3>
                    <span class="ex-muscle">{length}</span>
                </div>
            </div>
            <p class="warm-hint">"Tap a move to see how."</p>
            <ul class="warm-moves">{rows}</ul>
            <div class="ex-foot">
                <Show when=move || !done.get()>
                    <button class="primary" on:click=finish>
                        "Warm-up done"
                    </button>
                </Show>
                <details class="why">
                    <summary>"Why warm up?"</summary>
                    <p>
                        "A warm-up improved performance in 79% of the measures studied ("
                        <a href="https://doi.org/10.1519/JSC.0b013e3181c643a0" target="_blank" rel="noopener">
                            "Fradkin et al. 2010"
                        </a>
                        "). Easy cardio first, then moves through a full range, is the order the research recommends: moving warm-ups help strength and power, while long held stretches can sap them ("
                        <a href="https://doi.org/10.1136/bjsports-2014-094228" target="_blank" rel="noopener">
                            "McCrary et al. 2015"
                        </a>
                        "; "
                        <a href="https://doi.org/10.1007/s00421-011-1879-2" target="_blank" rel="noopener">
                            "Behm and Chaouachi 2011"
                        </a>
                        ")."
                    </p>
                </details>
            </div>
        }
    };
    let summary = move || {
        if done.get() {
            "Done".to_string()
        } else {
            let n = moves.with(Vec::len);
            format!(
                "{n} {} · {}",
                if n == 1 { "part" } else { "parts" },
                length()
            )
        }
    };
    view! {
        <section
            class="card warm-card"
            id="warm-up"
            class:current=warm_open
            class:folded=move || !warm_open.get()
            class:complete=done
        >
            {move || {
                if warm_open.get() {
                    open_view().into_any()
                } else {
                    view! {
                        <div class="ex-line-text">
                            <h3>"Warm-up"</h3>
                            <span class="ex-line-sum">{summary}</span>
                        </div>
                        <Show when=move || done.get()>
                            <span class="ex-line-done" aria-hidden="true">
                                <Svg icon=Icon::Check />
                            </span>
                        </Show>
                        <button
                            class="ex-line"
                            aria-label=move || format!("Warm-up: {}", summary())
                            on:click=move |_| {
                                focus.ex.set(None);
                                focus.warm.set(true);
                            }
                        ></button>
                    }
                    .into_any()
                }
            }}
        </section>
    }
}

/// Rest after a warm-up set, in seconds.
const WARM_UP_REST_S: u16 = 60;

fn get_set(d: &AppData, ei: usize, si: usize) -> Option<&SetLog> {
    d.active.as_ref()?.exercises.get(ei)?.sets.get(si)
}

fn edit_set(state: RwSignal<AppData>, ei: usize, si: usize, f: impl FnOnce(&mut SetLog)) {
    state.update(|d| {
        if let Some(set) = d
            .active
            .as_mut()
            .and_then(|w| w.exercises.get_mut(ei))
            .and_then(|e| e.sets.get_mut(si))
        {
            f(set);
        }
    });
}

/// "1", "2" for working sets (warm-ups don't take a number), or the type's letter.
fn set_label(d: &AppData, ei: usize, si: usize) -> String {
    let Some(e) = d.active.as_ref().and_then(|w| w.exercises.get(ei)) else {
        return String::new();
    };
    let Some(set) = e.sets.get(si) else {
        return String::new();
    };
    match set.kind.letter() {
        Some(l) => l.to_string(),
        None => {
            let n = e.sets[..=si]
                .iter()
                .filter(|s| s.kind != SetKind::Warmup)
                .count();
            n.to_string()
        }
    }
}

/// Reads "62.5" or "62,5". Anything else, including negatives, is None.
fn parse_num(text: &str) -> Option<f32> {
    text.trim()
        .replace(',', ".")
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

/// How far a row slides to show its Delete button.
const SWIPE_OPEN: f64 = -88.0;

#[component]
fn SetRow(
    ei: usize,
    si: usize,
    rest_s: u16,
    prev: Option<String>,
    rep_hint: String,
    rir_hint: String,
) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let timer = expect_context::<RestTimer>();
    let menus = expect_context::<Menus>();
    let focus = expect_context::<Focus>();
    let reps_input = NodeRef::<Input>::new();
    let weight_input = NodeRef::<Input>::new();
    let units = state.with_untracked(|d| d.settings.units);
    // A weight can change from outside its field: the weight for the rest
    // that set 1 offers. Typing stores what is typed, so a field that already
    // says the set's weight is left alone.
    let kg = Memo::new(move |_| state.with(|d| get_set(d, ei, si).map(|s| s.weight_kg)));
    // The plates a side, under the next set of a barbell lift only.
    let plates = Memo::new(move |_| {
        state.with(|d| {
            let e = d.active.as_ref()?.exercises.get(ei)?;
            let barbell =
                exercise(&e.planned.exercise_id).is_some_and(|x| x.load() == Load::Barbell);
            let next = e.sets.iter().position(|s| !s.done);
            (barbell && next == Some(si)).then_some(())?;
            let weight = units.from_kg(e.sets[si].weight_kg);
            let (bar, plates) = (units.bar(), units.plates());
            // After warm-ups, the plates already on the bar stay on.
            let ramped = e.sets.iter().any(|s| !s.counts());
            let side = match e.sets.iter().find(|s| s.counts()) {
                Some(work) if ramped => {
                    on_the_way(weight, units.from_kg(work.weight_kg), bar, plates)?
                }
                _ => per_side(weight, bar, plates)?,
            };
            Some(if side.is_empty() {
                "Empty bar".to_string()
            } else {
                let each: Vec<String> = side.iter().map(|&p| fmt_kg(p)).collect();
                format!("Each side: {}", each.join(" + "))
            })
        })
    });
    Effect::new(move |_| {
        if let (Some(kg), Some(el)) = (kg.get(), weight_input.get())
            && units.to_kg(parse_num(&el.value()).unwrap_or(0.0)) != kg
        {
            el.set_value(&if kg > 0.0 {
                units.fmt(kg)
            } else {
                String::new()
            });
        }
    });
    // Going into a field selects what is in it, so typing replaces the
    // pre-filled weight or reps. The mouseup that ends the tap would put a
    // caret back in place of the selection, so the first one is cancelled;
    // a second tap places the caret, to fix one digit. Blur always comes
    // before the next field's focus, so one flag serves the row.
    let fresh = StoredValue::new(false);
    let select_all =
        move |ev: leptos::ev::Targeted<web_sys::FocusEvent, web_sys::HtmlInputElement>| {
            ev.target().select();
            fresh.set_value(true);
        };
    let keep_selection = move |ev: web_sys::MouseEvent| {
        if fresh.get_value() {
            ev.prevent_default();
            fresh.set_value(false);
        }
    };
    let settle = move |_| fresh.set_value(false);
    let initial = state
        .with_untracked(|d| get_set(d, ei, si).cloned())
        .unwrap_or_default();
    let weight_text = if initial.weight_kg > 0.0 {
        units.fmt(initial.weight_kg)
    } else {
        String::new()
    };
    let reps_text = if initial.reps > 0 {
        initial.reps.to_string()
    } else {
        String::new()
    };
    let rir_text = initial.rir.map(|r| r.to_string()).unwrap_or_default();
    let done = move || state.with(|d| get_set(d, ei, si).is_some_and(|s| s.done));
    let label = move || state.with(|d| set_label(d, ei, si));
    let kind = move || state.with(|d| get_set(d, ei, si).map(|s| s.kind).unwrap_or_default());
    // The set to do next in this exercise stands out from the ones after it.
    let up_next = Memo::new(move |_| {
        state.with(|d| {
            let e = d.active.as_ref().and_then(|w| w.exercises.get(ei));
            e.and_then(|e| e.sets.iter().position(|s| !s.done)) == Some(si)
        })
    });

    // Tick a set: it needs reps first. Completing a set starts the rest timer.
    let tick = move |_| {
        fx::unlock_sound();
        let mut rest = false;
        let mut needs_reps = false;
        edit_set(state, ei, si, |s| {
            if s.done {
                s.done = false;
            } else if s.reps == 0 {
                needs_reps = true;
            } else {
                s.done = true;
                rest = true;
            }
        });
        if rest {
            // A warm-up rests about as long as changing the plates takes.
            let warm = state
                .with_untracked(|d| get_set(d, ei, si).is_some_and(|s| s.kind == SetKind::Warmup));
            timer.start(if warm { WARM_UP_REST_S } else { rest_s });
            // Warm-ups left behind a working set were skipped.
            state.update(|d| {
                if let Some(e) = d.active.as_mut().and_then(|w| w.exercises.get_mut(ei)) {
                    e.skip_warm_ups();
                }
            });
        }
        if needs_reps && let Some(input) = reps_input.get() {
            let _ = input.focus();
        }
        // This exercise is the one in hand until its last set is ticked;
        // then the next one in the session opens.
        let finished = state.with_untracked(|d| {
            d.active
                .as_ref()
                .and_then(|w| w.exercises.get(ei))
                .is_some_and(|e| e.sets.iter().all(|s| s.done))
        });
        focus.warm.set(false);
        focus.ex.set((!finished).then_some(ei));
    };

    // Swipe left to reveal Delete. A drag that starts mostly vertical is a scroll.
    let offset = RwSignal::new(0.0_f64);
    let drag = StoredValue::new(None::<(f64, f64, f64, bool)>);
    let on_down = move |ev: web_sys::PointerEvent| {
        drag.set_value(Some((
            f64::from(ev.client_x()),
            f64::from(ev.client_y()),
            offset.get_untracked(),
            false,
        )));
    };
    let on_move = move |ev: web_sys::PointerEvent| {
        let Some((x0, y0, base, sliding)) = drag.get_value() else {
            return;
        };
        let dx = f64::from(ev.client_x()) - x0;
        let dy = f64::from(ev.client_y()) - y0;
        if !sliding {
            if dy.abs() > 10.0 && dy.abs() > dx.abs() {
                drag.set_value(None);
                return;
            }
            if dx.abs() < 10.0 {
                return;
            }
            drag.set_value(Some((x0, y0, base, true)));
            // Keep getting moves once the finger or mouse leaves the row. Only
            // now, so a plain tap still reaches the field or button under it.
            if let Some(row) = ev
                .current_target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            {
                let _ = row.set_pointer_capture(ev.pointer_id());
            }
        }
        offset.set((base + dx).clamp(SWIPE_OPEN - 24.0, 0.0));
    };
    let on_up = move |_: web_sys::PointerEvent| {
        if let Some((_, _, _, true)) = drag.get_value() {
            offset.update(|o| {
                *o = if *o < SWIPE_OPEN / 2.0 {
                    SWIPE_OPEN
                } else {
                    0.0
                }
            });
        }
        drag.set_value(None);
    };
    let delete = move |_| {
        state.update(|d| {
            if let Some(w) = d.active.as_mut() {
                w.delete_set(ei, si);
            }
        })
    };
    let revealed = move || offset.get() < 0.0;
    let no_prev = prev.is_none();

    view! {
        <div class="set-wrap">
            <button
                class="set-del"
                tabindex="-1"
                aria-hidden=move || (!revealed()).to_string()
                on:click=delete
            >
                "Delete"
            </button>
            <div
                class="set"
                class:done=done
                class:now=up_next
                class:sliding=move || drag.with_value(|d| d.is_some_and(|d| d.3))
                style:transform=move || format!("translateX({}px)", offset.get())
                on:pointerdown=on_down
                on:pointermove=on_move
                on:pointerup=on_up
                on:pointercancel=on_up
            >
                <button
                    class="n"
                    class:typed=move || !kind().is_normal()
                    aria-label=move || format!("Set {}, {}. Change type", label(), kind().name().to_lowercase())
                    aria-haspopup="dialog"
                    on:click=move |_| {
                        menus.set.set(Some((ei, si)));
                        menus.set_open.set(true);
                    }
                >
                    {label}
                </button>
                <span class="prev" class:none=no_prev>
                    {prev.unwrap_or_else(|| "–".to_string())}
                </span>
                <input
                    type="text"
                    inputmode="decimal"
                    placeholder=move || if done() { "–" } else { units.weight() }
                    aria-label=format!("Weight in {}", units.weight())
                    on:focus:target=select_all
                    on:mouseup=keep_selection
                    on:blur=settle
                    node_ref=weight_input
                    value=weight_text
                    on:input:target=move |ev| {
                        let kg = units.to_kg(parse_num(&ev.target().value()).unwrap_or(0.0));
                        edit_set(state, ei, si, |s| s.weight_kg = kg);
                    }
                />
                <input
                    type="text"
                    inputmode="numeric"
                    placeholder=rep_hint
                    aria-label="Reps"
                    on:focus:target=select_all
                    on:mouseup=keep_selection
                    on:blur=settle
                    node_ref=reps_input
                    value=reps_text
                    on:input:target=move |ev| {
                        let reps = parse_num(&ev.target().value()).map_or(0, |v| v.min(99.0) as u8);
                        edit_set(state, ei, si, |s| s.reps = reps);
                    }
                />
                <input
                    type="text"
                    inputmode="numeric"
                    placeholder=move || if done() { "–".to_string() } else { rir_hint.clone() }
                    aria-label="Reps in reserve"
                    on:focus:target=select_all
                    on:mouseup=keep_selection
                    on:blur=settle
                    value=rir_text
                    on:input:target=move |ev| {
                        let rir = parse_num(&ev.target().value()).map(|v| v.min(10.0) as u8);
                        edit_set(state, ei, si, |s| s.rir = rir);
                    }
                />
                <button class="tick" aria-label="Mark set done" aria-pressed=move || done().to_string() on:click=tick>
                    <Svg icon=Icon::Check />
                </button>
            </div>
        </div>
        {move || plates.get().map(|t| view! { <p class="plates">{t}</p> })}
    }
}

/// Set type, and deleting the set (the same as swiping it away).
#[component]
fn SetMenu() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let menus = expect_context::<Menus>();
    let Some((ei, si)) = menus.set.get_untracked() else {
        return ().into_any();
    };
    let kind = move || state.with(|d| get_set(d, ei, si).map(|s| s.kind));
    let options = SetKind::ALL
        .into_iter()
        .map(|k| {
            let hint = match k {
                SetKind::Normal => "Counts toward progress and volume.",
                SetKind::Warmup => "Lighter, before the working sets. Doesn't count.",
                SetKind::Drop => "Lighter, straight after a working set. Counts toward volume.",
                SetKind::Failure => "Taken to failure on purpose. Use sparingly.",
            };
            view! {
                <button
                    class="option"
                    aria-pressed=move || (kind() == Some(k)).to_string()
                    on:click=move |_| {
                        edit_set(state, ei, si, |s| s.kind = k);
                        menus.set_open.set(false);
                    }
                >
                    <strong>{k.name()}</strong>
                    <span class="muted">{hint}</span>
                </button>
            }
        })
        .collect_view();
    let delete = move |_| {
        state.update(|d| {
            if let Some(w) = d.active.as_mut() {
                w.delete_set(ei, si);
            }
        });
        menus.set_open.set(false);
    };
    view! {
        <div class="options">{options}</div>
        <button class="danger wide" on:click=delete>
            "Delete set"
        </button>
    }
    .into_any()
}

/// Swap, note, reorder or remove one exercise of the workout in progress.
#[component]
fn ExerciseMenu() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let menus = expect_context::<Menus>();
    let focus = expect_context::<Focus>();
    let Some(ei) = menus.exercise.get_untracked() else {
        return ().into_any();
    };
    let Some((id, note, count)) = state.with_untracked(|d| {
        let w = d.active.as_ref()?;
        let e = w.exercises.get(ei)?;
        Some((
            e.planned.exercise_id.clone(),
            e.note.clone(),
            w.exercises.len(),
        ))
    }) else {
        return ().into_any();
    };
    let close = move || menus.exercise_open.set(false);
    let for_good = RwSignal::new(false);
    let swaps = state.with_untracked(|d| {
        alternatives(&id, &d.settings.equipment)
            .into_iter()
            .filter(|e| d.settings.allows(e))
            .collect::<Vec<_>>()
    });
    let no_swaps = swaps.is_empty().then(|| {
        view! { <p class="muted">"No other exercise for this movement suits your equipment and joints."</p> }
    });
    let swaps = swaps
        .into_iter()
        .map(|alt| {
            let alt_id = alt.id;
            let gear = gear(alt);
            view! {
                <button
                    class="option"
                    on:click=move |_| {
                        state.update(|d| d.swap_exercise(ei, alt_id, for_good.get_untracked()));
                        close();
                    }
                >
                    <strong>{alt.name}</strong>
                    <span class="muted">{gear}</span>
                </button>
            }
        })
        .collect_view();
    let draft = RwSignal::new(note);
    let save_note = move |_| {
        let text = draft.get_untracked().trim().to_string();
        state.update(|d| {
            if let Some(e) = d.active.as_mut().and_then(|w| w.exercises.get_mut(ei)) {
                e.note = text;
            }
        });
        close();
    };
    let shift = move |to: usize| {
        state.update(|d| {
            if let Some(w) = d.active.as_mut() {
                w.move_exercise(ei, to);
            }
        });
        // Options belong to the open exercise, so it stays open as it moves.
        focus.ex.set(Some(to));
        close();
    };
    let confirm_remove = RwSignal::new(false);
    let remove = move |_| {
        if !confirm_remove.get_untracked() {
            confirm_remove.set(true);
            return;
        }
        state.update(|d| {
            if let Some(w) = d.active.as_mut() {
                w.remove_exercise(ei);
            }
        });
        focus.ex.set(None);
        close();
    };

    view! {
        <h3 class="menu-title">{exercise_name(&id)}</h3>
        <section class="menu-part">
            <h4>"Swap exercise"</h4>
            <div class="seg" role="group" aria-label="Swap for">
                <button type="button" aria-pressed=move || (!for_good.get()).to_string() on:click=move |_| for_good.set(false)>
                    "Just today"
                </button>
                <button type="button" aria-pressed=move || for_good.get().to_string() on:click=move |_| for_good.set(true)>
                    "Every time"
                </button>
            </div>
            {no_swaps}
            <div class="options">{swaps}</div>
        </section>
        <section class="menu-part">
            <h4>
                <label for="exercise-note">"Note"</label>
            </h4>
            <textarea
                id="exercise-note"
                rows="2"
                maxlength="300"
                placeholder="Seat height, grip, how it felt"
                prop:value=move || draft.get()
                on:input:target=move |ev| draft.set(ev.target().value())
            ></textarea>
            <button class="wide" on:click=save_note>
                "Save note"
            </button>
        </section>
        <section class="menu-part">
            <h4>"Order"</h4>
            <div class="row">
                <button disabled={ei == 0} on:click=move |_| shift(ei.saturating_sub(1))>
                    "Move up"
                </button>
                <button disabled={ei + 1 >= count} on:click=move |_| shift(ei + 1)>
                    "Move down"
                </button>
            </div>
        </section>
        <button class="danger wide" on:click=remove>
            {move || if confirm_remove.get() { "Tap again to remove" } else { "Remove from this workout" }}
        </button>
    }
    .into_any()
}

/// This week's sessions done, and planned: the plan's, or those done plus
/// the ones the coach left when it changed the rest of the week.
pub fn week_counts(d: &AppData, this_week: i64) -> (usize, usize) {
    let done = d
        .logs
        .iter()
        .filter(|w| local_week(w.started_ms) == this_week)
        .count();
    let planned = match d.week_plan_now(this_week) {
        Some(w) => done + w.sessions.len(),
        None => d.plan.as_ref().map_or(0, |p| p.sessions.len()),
    };
    (done, planned)
}
