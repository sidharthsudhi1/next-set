//! One sheet for any exercise or warm-up move, opened wherever it is named:
//! how to do it, with its demo; the dose and next target when it was opened
//! from a session; and what was done last time.

use crate::body_map::body_map;
use crate::fx::set_word;
use crate::progress_tab::LiftLink;
use crate::sheet::Sheet;
use crate::workout_tab::{gear, target};
use crate::{Tab, WorkoutOpen, fmt_date, local_week, now_ms, scroll_to_top};
use engine::block::deload_dose;
use engine::catalog::{exercise, strains};
use engine::cues::cues;
use engine::data::AppData;
use engine::demos::demo;
use engine::log::{exercise_history, fmt_set};
use engine::program::{PlannedExercise, fmt_rest};
use engine::progression::Step;
use engine::warmup;
use leptos::prelude::*;

/// What the sheet shows: an exercise or warm-up move, and its planned dose
/// when it was opened from a session.
#[derive(Clone)]
struct Shown {
    id: String,
    planned: Option<PlannedExercise>,
}

/// Opens the exercise sheet. The app provides one.
#[derive(Clone, Copy)]
pub struct ExerciseSheet {
    open: RwSignal<bool>,
    shown: RwSignal<Option<Shown>>,
}

impl ExerciseSheet {
    pub fn new() -> Self {
        Self {
            open: RwSignal::new(false),
            shown: RwSignal::new(None),
        }
    }

    /// Shows the exercise or warm-up move `id`. `planned` is its dose as the
    /// plan has it, before any deload: the sheet adds this week's deload.
    pub fn show(self, id: &str, planned: Option<PlannedExercise>) {
        self.shown.set(Some(Shown {
            id: id.to_string(),
            planned,
        }));
        self.open.set(true);
    }
}

fn name(id: &str) -> Option<&'static str> {
    exercise(id)
        .map(|e| e.name)
        .or_else(|| warmup::find(id).map(|m| m.name))
}

#[component]
pub fn ExerciseInfo() -> impl IntoView {
    let sheet = expect_context::<ExerciseSheet>();
    let title = Signal::derive(move || {
        sheet
            .shown
            .with(|s| s.as_ref().and_then(|s| name(&s.id)).unwrap_or("Exercise"))
    });
    view! {
        <Sheet open=sheet.open title>
            <Contents />
        </Sheet>
    }
}

#[component]
fn Contents() -> impl IntoView {
    let sheet = expect_context::<ExerciseSheet>();
    let state = expect_context::<RwSignal<AppData>>();
    let tab = expect_context::<RwSignal<Tab>>();
    let workout = expect_context::<WorkoutOpen>();
    // Built once per exercise shown. Data saved while it is open (a cloud
    // merge, say) doesn't rebuild it, so the demo keeps playing.
    move || {
        let Shown { id, planned } = sheet.shown.get()?;
        let ex = exercise(&id);
        let steps = match (ex, warmup::find(&id)) {
            (Some(_), _) => cues(&id),
            (None, Some(m)) => m.cues,
            (None, None) => return None,
        };
        let top = ex.map(|ex| {
            view! {
                <div class="ex-top">
                    <span class="chip muscle">{ex.primary.name()}</span>
                    <span class="muted">{gear(ex)}</span>
                </div>
                {ex.load().note().map(|n| view! { <p class="load-note">{n}</p> })}
            }
        });
        // The player exists only while the sheet is open, so closing it
        // stops the video.
        let video = demo(&id).map(|v| {
            let src = format!("https://www.youtube-nocookie.com/embed/{v}?playsinline=1&rel=0");
            let title = format!("{} demo", name(&id).unwrap_or_default());
            view! {
                <div class="how-video">
                    <Show when=move || sheet.open.get()>
                        <iframe
                            src=src.clone()
                            title=title.clone()
                            allow="encrypted-media; picture-in-picture; fullscreen"
                            allowfullscreen=true
                        ></iframe>
                    </Show>
                </div>
            }
        });
        let steps = steps.iter().map(|c| view! { <li>{*c}</li> }).collect_view();
        let facts = ex.map(|ex| {
            let works = std::iter::once(ex.primary)
                .chain(ex.secondary.iter().copied())
                .map(|m| m.name())
                .collect::<Vec<_>>()
                .join(", ");
            let loads = strains(&id)
                .iter()
                .map(|j| j.name())
                .collect::<Vec<_>>()
                .join(", ");
            view! {
                <div class="ex-works">
                {body_map(|m| {
                    if m == ex.primary {
                        0.99
                    } else if ex.secondary.contains(&m) {
                        0.35
                    } else {
                        0.0
                    }
                })}
                <dl class="how-facts">
                    <dt>"Works"</dt>
                    <dd>{works}</dd>
                    {(!loads.is_empty()).then(|| view! {
                        <dt>"Loads"</dt>
                        <dd>{loads}</dd>
                    })}
                </dl>
                </div>
            }
        });
        let plan = planned.map(|pe| state.with_untracked(|d| plan_part(&pe, d)));
        // The lift's page in Progress, unless that is where the sheet was opened.
        let on_lift_page = tab.get_untracked() == Tab::Progress && !workout.0.get_untracked();
        let history = state.with_untracked(|d| history_part(&id, d, !on_lift_page));
        Some(view! {
            {top}
            {video}
            <h3 class="how-head">"How to do it"</h3>
            <ol class="how-steps">{steps}</ol>
            {facts}
            {plan}
            {history}
        })
    }
}

/// The dose this week, and the next target with why.
fn plan_part(pe: &PlannedExercise, d: &AppData) -> impl IntoView + use<> {
    let deload = d.block(local_week(now_ms())).is_some_and(|b| b.deload());
    let pe = if deload { deload_dose(pe) } else { pe.clone() };
    let t = target(&pe, d, deload);
    let dose = format!(
        "{} {} × {}–{} reps · {}–{} reps in reserve · rest {}",
        pe.sets,
        set_word(pe.sets.into()),
        pe.rep_min,
        pe.rep_max,
        pe.rir_min,
        pe.rir_max,
        fmt_rest(pe.rest_s)
    );
    let units = d.settings.units;
    let goal = match t.step {
        Step::Start => None,
        _ if t.weight_kg > 0.0 => Some(format!("Next: {} × {}.", units.text(t.weight_kg), t.reps)),
        _ => Some(format!("Next: {} reps.", t.reps)),
    };
    view! {
        <section class="ex-plan">
            <h3>"In your plan"</h3>
            <p class="plan-dose">{dose}</p>
            <p class="plan-next">
                {goal.map(|g| view! { <strong>{g}</strong> " " })}
                {t.reason(&pe, units)}
            </p>
            {deload.then(|| view! { <p class="muted">"Deload week: half the sets and about 10% lighter."</p> })}
        </section>
    }
}

/// Last time and the best estimated max, or nothing before the first time.
fn history_part(id: &str, d: &AppData, see_progress: bool) -> Option<impl IntoView + use<>> {
    let sheet = expect_context::<ExerciseSheet>();
    let tab = expect_context::<RwSignal<Tab>>();
    let workout = expect_context::<WorkoutOpen>();
    let link = expect_context::<LiftLink>();
    let entries = exercise_history(&d.logs, id);
    let last = entries.last()?;
    let units = d.settings.units;
    let set = match last.best.rir {
        Some(r) => format!("{} @ RIR {r}", fmt_set(&last.best, units)),
        None => fmt_set(&last.best, units),
    };
    let best = entries.iter().map(|h| h.e1rm).fold(0.0, f32::max);
    let id = id.to_string();
    let open_page = move |_| {
        sheet.open.set(false);
        link.0.set(Some(id.clone()));
        // The workout carries on behind the bar above the tabs.
        workout.0.set(false);
        tab.set(Tab::Progress);
        scroll_to_top();
    };
    Some(view! {
        <section class="ex-history">
            <h3>"Your history"</h3>
            <dl class="how-facts">
                <dt>"Last time"</dt>
                <dd>{format!("{} · {set}", fmt_date(last.started_ms))}</dd>
                {(best > 0.0).then(|| view! {
                    <dt>"Best estimated max"</dt>
                    <dd>{format!("{} {}", units.fmt_whole(best), units.weight())}</dd>
                })}
            </dl>
            {see_progress.then(|| view! {
                <button class="small" on:click=open_page>"See progress"</button>
            })}
        </section>
    })
}
