//! Progress, in three parts. Overview: headline numbers, workouts per week, a
//! month calendar, muscle volume over 1, 4 or 12 weeks, and past workouts to
//! edit or delete. Lifts: a page per exercise with its trend and best weights.
//! Body: bodyweight and tape measurements.

use crate::body_map::body_map;
use crate::coach::{CHECKIN, Mode, configured, new_id};
use crate::exercise_sheet::ExerciseSheet;
use crate::fx::{Ticker, fmt_int, set_word};
use crate::height::{Height, HeightField};
use crate::icons::{Icon, Svg};
use crate::sheet::Sheet;
use crate::units::units;
use crate::workout_tab::ask_coach;
use crate::{fmt_date, local_week, now_ms, scroll_to_top};
use engine::body::{BodyEntry, Measure, series};
use engine::catalog::{Muscle, exercise};
use engine::data::AppData;
use engine::goal_card::{GoalCard, goal_card};
use engine::log::{
    HistoryEntry, RECORD_REPS, WorkoutLog, best_for_reps, exercise_history, fmt_kg, fmt_set,
    logged_exercise_ids, sets_done, volume_kg, week_streak,
};
use engine::standards::Sex;
use engine::units::Units;
use engine::volume::{fmt_sets, logged_volume, sets};
use leptos::prelude::*;
use wasm_bindgen::JsValue;

const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const WEEKS_SHOWN: i64 = 12;
/// Past workouts listed before "Show all".
const WORKOUTS_SHOWN: usize = 10;
const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Overview,
    Lifts,
    Body,
}

/// A lift whose page Progress opens on next, set by the exercise sheet.
#[derive(Clone, Copy)]
pub struct LiftLink(pub RwSignal<Option<String>>);

fn name(id: &str) -> &'static str {
    exercise(id).map_or("Unknown exercise", |e| e.name)
}

fn e1rm_text(h: &HistoryEntry, units: Units) -> String {
    if h.e1rm > 0.0 {
        format!("est. max {} {}", units.fmt_whole(h.e1rm), units.weight())
    } else {
        String::new()
    }
}

/// `values` spread over a `size` box, oldest left, highest on top. Nothing
/// with fewer than two; level values run along the middle.
fn points(values: &[f32], (w, h): (f32, f32), pad: f32) -> Option<Vec<(f32, f32)>> {
    if values.len() < 2 {
        return None;
    }
    let (lo, hi) = values
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let last = values.len() - 1;
    Some(
        values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let x = pad + i as f32 / last as f32 * (w - 2.0 * pad);
                let y = if hi > lo {
                    h - pad - (v - lo) / (hi - lo) * (h - 2.0 * pad)
                } else {
                    h / 2.0
                };
                (x, y)
            })
            .collect(),
    )
}

fn join(xy: &[(f32, f32)]) -> String {
    xy.iter()
        .map(|(x, y)| format!("{x:.1},{y:.1}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A line chart of `values`, oldest first, or nothing with fewer than two.
/// The highest and lowest values label its two rules.
fn line_chart(values: &[f32], summary: String) -> Option<impl IntoView + use<>> {
    let (w, h, pad) = (320.0, 132.0, 14.0);
    let xy = points(values, (w, h), pad)?;
    let (lo, hi) = values
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let line = join(&xy);
    let area = format!("{pad:.1},{h:.1} {line} {:.1},{h:.1}", w - pad);
    let last = xy.len() - 1;
    // A dot for every workout would smear into the line past a couple of dozen.
    let dots = xy
        .iter()
        .enumerate()
        .filter(|(i, _)| *i == last || xy.len() <= 24)
        .map(|(i, (x, y))| {
            view! {
                <circle class:last={i == last} cx=format!("{x:.1}") cy=format!("{y:.1}") r={if i == last { "5" } else { "2.5" }} />
            }
        })
        .collect_view();
    Some(view! {
        <div class="chart">
            {(hi > lo).then(|| view! {
                <span class="hi" aria-hidden="true">{fmt_kg(hi.round())}</span>
                <span class="lo" aria-hidden="true">{fmt_kg(lo.round())}</span>
            })}
            <svg class="trend" viewBox="0 0 320 132" role="img" aria-label=summary.clone()>
                <path class="rules" d="M0 14H320M0 118H320" />
                <polygon class="area" points=area />
                <polyline points=line pathLength="1" />
                {dots}
            </svg>
        </div>
        <p class="muted trend-caption">{summary}</p>
    })
}

#[component]
pub fn ProgressTab() -> impl IntoView {
    let link = expect_context::<LiftLink>();
    let linked = link.0.get_untracked();
    if linked.is_some() {
        link.0.set(None);
    }
    let part = RwSignal::new(if linked.is_some() {
        Part::Lifts
    } else {
        Part::Overview
    });
    // The lift whose page is open in Lifts.
    let lift = RwSignal::new(linked);
    let editing = RwSignal::new(None::<i64>);
    let edit_open = RwSignal::new(false);
    let parts = [
        (Part::Overview, "Overview"),
        (Part::Lifts, "Lifts"),
        (Part::Body, "Body"),
    ]
    .map(|(p, label)| {
        view! {
            <button
                type="button"
                aria-pressed=move || (part.get() == p).to_string()
                on:click=move |_| {
                    part.set(p);
                    lift.set(None);
                }
            >
                {label}
            </button>
        }
    });
    view! {
        <div class="seg parts" role="group" aria-label="Progress views">
            {parts}
        </div>
        {move || match part.get() {
            Part::Overview => view! { <Overview part editing edit_open /> }.into_any(),
            Part::Lifts => view! { <Lifts lift /> }.into_any(),
            Part::Body => view! { <Body /> }.into_any(),
        }}
        <Sheet open=edit_open title="Edit workout">
            <EditWorkout editing edit_open />
        </Sheet>
    }
}

#[component]
fn Overview(
    part: RwSignal<Part>,
    editing: RwSignal<Option<i64>>,
    edit_open: RwSignal<bool>,
) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let goal = Memo::new(move |_| state.with(|d| goal_card(d, now_ms(), &fmt_date)));
    view! {
        {move || goal.get().map(|card| goal_tag(card, part))}
        {move || state.with(headline)}
        <MuscleVolume />
        <Calendar />
        <Workouts editing edit_open />
    }
}

/// How the goal is going, for the goals with something to follow.
fn goal_tag(card: GoalCard, part: RwSignal<Part>) -> impl IntoView {
    let number = card.number.map(|(number, what)| {
        let (value, unit) = number.split_once(' ').unwrap_or((&number, ""));
        view! {
            <p class="tag-num">{value.to_string()} " " <small>{unit.to_string()}</small></p>
            <p class="tag-sub">{what}</p>
        }
    });
    view! {
        <section class="goal-card">
            <div class="tag">
                <h2>{card.title}</h2>
                {number}
                {card.line.map(|line| view! { <p class="goal-line">{line}</p> })}
                <p class="goal-line">{card.lifts}</p>
                {card.hint.map(|hint| view! { <p class="tag-sub">{hint}</p> })}
                <button type="button" on:click=move |_| part.set(Part::Body)>
                    "Add a measurement"
                </button>
            </div>
        </section>
    }
}

/// Stats, the coach check-in and workouts per week, once there is a workout.
fn headline(d: &AppData) -> Option<impl IntoView + use<>> {
    if d.logs.is_empty() {
        return None;
    }
    let now = now_ms();
    let this_week = local_week(now);
    let weeks: Vec<i64> = d.logs.iter().map(|w| local_week(w.started_ms)).collect();
    let planned = d.plan.as_ref().map_or(0, |p| p.sessions.len());
    let this_count = weeks.iter().filter(|w| **w == this_week).count();
    let streak = week_streak(&weeks, this_week);
    let units = d.settings.units;
    let kg_week: f32 = d
        .logs
        .iter()
        .filter(|w| w.started_ms >= now - WEEK_MS)
        .map(volume_kg)
        .sum();
    let counts: Vec<usize> = (0..WEEKS_SHOWN)
        .map(|i| {
            let wk = this_week - (WEEKS_SHOWN - 1) + i;
            weeks.iter().filter(|w| **w == wk).count()
        })
        .collect();
    let top = counts
        .iter()
        .copied()
        .max()
        .unwrap_or(0)
        .max(planned)
        .max(1) as f32;
    let label = format!(
        "Workouts per week over the last 12 weeks, oldest first: {}.",
        counts
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    );
    let columns = counts
        .iter()
        .map(|&c| {
            view! {
                <span class="wk">
                    <i
                        class:some={c > 0}
                        class:hit={planned > 0 && c >= planned}
                        style:height=format!("{:.0}%", c as f32 / top * 100.0)
                    ></i>
                </span>
            }
        })
        .collect_view();
    let goal = (planned > 0).then(|| {
        view! { <span class="goal" style:bottom=format!("{:.0}%", planned as f32 / top * 100.0)></span> }
    });
    let stat = |label: &'static str, value: i64, unit: Option<String>| {
        view! {
            <div class="stat">
                <span class="k">{label}</span>
                <span class="v">
                    <Ticker value />
                    {unit.map(|u| view! { <small>{u}</small> })}
                </span>
            </div>
        }
    };
    Some(view! {
        <section class="stats" aria-label="Summary">
            {stat(
                "This week",
                this_count as i64,
                (planned > 0).then(|| format!(" / {planned}")),
            )}
            {stat("Week streak", i64::from(streak), None)}
            {stat("Workouts", d.logs.len() as i64, None)}
            {stat(
                match units {
                    Units::Metric => "Kg, last 7 days",
                    Units::Imperial => "Lb, last 7 days",
                },
                units.from_kg(kg_week).round() as i64,
                None,
            )}
        </section>
        {configured()
            .then(|| {
                view! {
                    <button
                        class="wide checkin"
                        on:click=move |_| ask_coach(Mode::Checkin, CHECKIN)
                    >
                        <Svg icon=Icon::Message />
                        "Weekly check-in with the coach"
                    </button>
                }
            })}
        <section class="card">
            <h2>"Workouts per week"</h2>
            <div class="weeks" role="img" aria-label=label>
                {goal}
                {columns}
            </div>
            <div class="axis" aria-hidden="true">
                <span>"12 weeks ago"</span>
                <span>"This week"</span>
            </div>
            {(planned > 0)
                .then(|| {
                    view! {
                        <p class="muted legend">{format!("Dashed line: your plan, {planned} a week.")}</p>
                    }
                })}
        </section>
    })
}

/// The month `offset` months from this one: its name, its days laid out from
/// Monday (with blanks before the 1st and after the last), each with whether a
/// workout happened, and how many days had one.
fn month(offset: i32, logs: &[WorkoutLog]) -> (String, Vec<Option<(u32, bool)>>, usize) {
    let now = js_sys::Date::new_0();
    // JavaScript rolls months past the end of a year over, both ways.
    let first = js_sys::Date::new_with_year_month_day(
        now.get_full_year(),
        now.get_month() as i32 + offset,
        1,
    );
    let (year, m) = (first.get_full_year(), first.get_month());
    let days = js_sys::Date::new_with_year_month_day(year, m as i32 + 1, 0).get_date();
    let mut trained: Vec<u32> = logs
        .iter()
        .filter_map(|w| {
            let d = js_sys::Date::new(&JsValue::from_f64(w.started_ms as f64));
            (d.get_full_year() == year && d.get_month() == m).then(|| d.get_date())
        })
        .collect();
    trained.sort_unstable();
    trained.dedup();
    let lead = (first.get_day() + 6) % 7;
    let mut cells: Vec<Option<(u32, bool)>> = vec![None; lead as usize];
    cells.extend((1..=days).map(|day| Some((day, trained.contains(&day)))));
    while !cells.len().is_multiple_of(7) {
        cells.push(None);
    }
    (
        format!("{} {year}", MONTH_NAMES[m as usize]),
        cells,
        trained.len(),
    )
}

#[component]
fn Calendar() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let offset = RwSignal::new(0i32);
    let shown = Memo::new(move |_| state.with(|d| month(offset.get(), &d.logs)));
    // Only the month's contents change, so the card itself doesn't animate in again.
    let rows = move || {
        shown.with(|(_, cells, _)| {
            cells
                .chunks(7)
                .map(|week| {
                    let days = week
                        .iter()
                        .map(|cell| match *cell {
                            Some((day, on)) => view! {
                                <td class:on=on>
                                    {day}
                                    {on.then(|| view! { <span class="sr-only">", workout"</span> })}
                                </td>
                            }
                            .into_any(),
                            None => view! { <td></td> }.into_any(),
                        })
                        .collect_view();
                    view! { <tr>{days}</tr> }
                })
                .collect_view()
        })
    };
    let heads = [
        ("M", "Monday"),
        ("T", "Tuesday"),
        ("W", "Wednesday"),
        ("T", "Thursday"),
        ("F", "Friday"),
        ("S", "Saturday"),
        ("S", "Sunday"),
    ]
    .map(|(short, day)| view! { <th scope="col" abbr=day>{short}</th> });
    let summary = move || match shown.with(|(_, _, count)| *count) {
        0 => "No workouts this month.".to_string(),
        1 => "Trained on 1 day this month.".to_string(),
        n => format!("Trained on {n} days this month."),
    };
    view! {
        <section class="card calendar">
            <div class="cal-head">
                <button
                    class="icon-btn back"
                    aria-label="Previous month"
                    on:click=move |_| offset.update(|o| *o -= 1)
                >
                    <Svg icon=Icon::ChevronDown />
                </button>
                <h2 id="cal-month">{move || shown.with(|(title, _, _)| title.clone())}</h2>
                // There is nothing to see after this month.
                {move || {
                    if offset.get() < 0 {
                        view! {
                            <button
                                class="icon-btn forward"
                                aria-label="Next month"
                                on:click=move |_| offset.update(|o| *o = (*o + 1).min(0))
                            >
                                <Svg icon=Icon::ChevronDown />
                            </button>
                        }
                        .into_any()
                    } else {
                        view! { <span class="cal-spacer"></span> }.into_any()
                    }
                }}
            </div>
            <table class="cal" aria-labelledby="cal-month">
                <thead>
                    <tr>{heads}</tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
            <p class="muted legend">{summary}</p>
        </section>
    }
}

/// Hard sets per muscle a week, averaged over 1, 4 or 12 weeks.
#[component]
fn MuscleVolume() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let weeks = RwSignal::new(1i64);
    let choices = [(1i64, "7 days"), (4, "4 weeks"), (12, "12 weeks")].map(|(n, label)| {
        view! {
            <button
                type="button"
                aria-pressed=move || (weeks.get() == n).to_string()
                on:click=move |_| weeks.set(n)
            >
                {label}
            </button>
        }
    });
    let body = move || {
        state.with(|d| {
            let n = weeks.get();
            let volume = logged_volume(&d.logs, now_ms() - n * WEEK_MS);
            let logged = match d.logs.len() {
                1 => "1 workout logged.".to_string(),
                n => format!("{n} workouts logged."),
            };
            let intro = if n == 1 {
                format!("Hard sets per muscle in the last 7 days, against your weekly target. {logged}")
            } else {
                format!(
                    "Hard sets per muscle a week, averaged over the last {n} weeks, against your target. {logged}"
                )
            };
            let bars = Muscle::ALL
                .iter()
                .map(|&m| {
                    let target = d.settings.target(m);
                    let done = sets(&volume, m) / n as f32;
                    // Halves stay readable; a 4- or 12-week average rounds to one decimal.
                    let done = (done * 10.0).round() / 10.0;
                    let width = format!("{:.0}%", (done / target * 100.0).min(100.0));
                    view! {
                        <li>
                            <span>{m.name()}</span>
                            <span class="bar">
                                <span class="fill" class:met={done >= target} style:width=width></span>
                            </span>
                            <span class="num">{format!("{} / {}", fmt_sets(done), fmt_sets(target))}</span>
                        </li>
                    }
                })
                .collect_view();
            let map = body_map(|m| {
                let done = (sets(&volume, m) / n as f32 * 10.0).round() / 10.0;
                done / d.settings.target(m)
            });
            view! {
                <p class="muted">{intro}</p>
                {map}
                <p class="map-key" aria-hidden="true">
                    <span class="some">"On the way"</span>
                    <span class="met">"Target met"</span>
                </p>
                <ul class="bars">{bars}</ul>
            }
        })
    };
    view! {
        <section class="card volume">
            <h2>"Muscle volume"</h2>
            <div class="seg" role="group" aria-label="Period">
                {choices}
            </div>
            {body}
        </section>
    }
}

/// Past workouts, newest first, each one editable.
#[component]
fn Workouts(editing: RwSignal<Option<i64>>, edit_open: RwSignal<bool>) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let show_all = RwSignal::new(false);
    move || {
        state.with(|d| {
            if d.logs.is_empty() {
                return view! {
                    <section class="card">
                        <h2>"Workouts"</h2>
                        <p class="muted">"Finish a workout to see history here."</p>
                    </section>
                }
                .into_any();
            }
            let units = d.settings.units;
            let total = d.logs.len();
            let shown = if show_all.get() {
                total
            } else {
                WORKOUTS_SHOWN
            };
            let rows = d
                .logs
                .iter()
                .rev()
                .take(shown)
                .map(|w| {
                    let ms = w.started_ms;
                    let date = fmt_date(ms);
                    let volume = units.from_kg(volume_kg(w)).round();
                    let mut meta = date.clone();
                    if let Some(min) = w.minutes().filter(|&m| m > 0) {
                        meta.push_str(&format!(" · {min} min"));
                    }
                    let sets = sets_done(w);
                    meta.push_str(&format!(" · {sets} {}", set_word(sets)));
                    if volume > 0.0 {
                        meta.push_str(&format!(" · {} {}", fmt_int(volume as i64), units.weight()));
                    }
                    if w.deload {
                        meta.push_str(" · deload");
                    }
                    view! {
                        <li>
                            <span class="workout-info">
                                <strong>{w.session_name.clone()}</strong>
                                <span class="muted">{meta}</span>
                            </span>
                            <button
                                class="small"
                                aria-label=format!("Edit {}, {date}", w.session_name)
                                on:click=move |_| {
                                    editing.set(Some(ms));
                                    edit_open.set(true);
                                }
                            >
                                "Edit"
                            </button>
                        </li>
                    }
                })
                .collect_view();
            let more = (total > shown).then(|| {
                view! {
                    <button class="wide" on:click=move |_| show_all.set(true)>
                        {format!("Show all {total}")}
                    </button>
                }
            });
            view! {
                <section class="card">
                    <h2>"Workouts"</h2>
                    <ul class="workouts">{rows}</ul>
                    {more}
                </section>
            }
            .into_any()
        })
    }
}

/// The sets of a finished workout, to correct or delete.
#[component]
fn EditWorkout(editing: RwSignal<Option<i64>>, edit_open: RwSignal<bool>) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let Some(log) = editing.get_untracked().and_then(|ms| {
        state.with_untracked(|d| d.logs.iter().find(|w| w.started_ms == ms).cloned())
    }) else {
        return ().into_any();
    };
    let units = state.with_untracked(|d| d.settings.units);
    let started = log.started_ms;
    let title = format!("{}, {}", log.session_name, fmt_date(started));
    let draft = RwSignal::new(log);
    // Rows are rebuilt only when a set is removed, so typing keeps its focus.
    let shape = Memo::new(move |_| {
        draft.with(|w| w.exercises.iter().map(|e| e.sets.len()).collect::<Vec<_>>())
    });
    let exercises = move || {
        shape
            .get()
            .into_iter()
            .enumerate()
            .map(|(ei, _)| {
                let (id, rows) = draft.with_untracked(|w| {
                    let e = &w.exercises[ei];
                    (e.planned.exercise_id.clone(), e.sets.clone())
                });
                let ex_name = name(&id);
                let mut working = 0;
                let rows = rows
                    .into_iter()
                    .enumerate()
                    .map(|(si, s)| {
                        let label = match s.kind.letter() {
                            Some(l) => l.to_string(),
                            None => {
                                working += 1;
                                working.to_string()
                            }
                        };
                        view! {
                            <li class="edit-set">
                                <span class="n">{label.clone()}</span>
                                <input
                                    type="text"
                                    inputmode="decimal"
                                    aria-label=format!("Weight in {}", units.weight())
                                    value=units.fmt(s.weight_kg)
                                    on:input:target=move |ev| {
                                        let text = ev.target().value().replace(',', ".");
                                        let typed = if text.trim().is_empty() { Ok(0.0) } else { text.trim().parse::<f32>() };
                                        if let Ok(kg) = typed.map(|w| units.to_kg(w))
                                            && kg.is_finite()
                                            && (0.0..=1000.0).contains(&kg)
                                        {
                                            draft.update(|w| w.exercises[ei].sets[si].weight_kg = kg);
                                        }
                                    }
                                />
                                <input
                                    type="text"
                                    inputmode="numeric"
                                    aria-label="Reps"
                                    value=s.reps.to_string()
                                    on:input:target=move |ev| {
                                        let text = ev.target().value();
                                        let reps = if text.trim().is_empty() { Ok(0) } else { text.trim().parse::<u8>() };
                                        if let Ok(reps) = reps {
                                            draft.update(|w| w.exercises[ei].sets[si].reps = reps);
                                        }
                                    }
                                />
                                <button
                                    class="icon-btn"
                                    aria-label=format!("Remove {ex_name} set {label}")
                                    on:click=move |_| draft.update(|w| {
                                        w.exercises[ei].sets.remove(si);
                                    })
                                >
                                    <Svg icon=Icon::Close />
                                </button>
                            </li>
                        }
                    })
                    .collect_view();
                view! {
                    <section class="menu-part">
                        <h4>{ex_name}</h4>
                        <div class="edit-head" aria-hidden="true">
                            <span>"Set"</span>
                            <span>{units.weight()}</span>
                            <span>"Reps"</span>
                            <span></span>
                        </div>
                        <ul class="edit-sets">{rows}</ul>
                    </section>
                }
            })
            .collect_view()
    };
    let save = move |_| {
        state.update(|d| d.edit_log(draft.get_untracked(), now_ms()));
        edit_open.set(false);
    };
    let sure = RwSignal::new(false);
    let delete = move |_| {
        if !sure.get_untracked() {
            sure.set(true);
            return;
        }
        state.update(|d| d.delete_log(started));
        edit_open.set(false);
    };
    view! {
        <h3 class="menu-title">{title}</h3>
        <p class="muted">"A set left at 0 reps is dropped."</p>
        {exercises}
        <button class="primary wide" on:click=save>
            "Save changes"
        </button>
        <button class="danger wide" on:click=delete>
            {move || if sure.get() { "Tap again to delete" } else { "Delete workout" }}
        </button>
    }
    .into_any()
}

#[component]
fn Lifts(lift: RwSignal<Option<String>>) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    move || {
        state.with(|d| match lift.get() {
            Some(id) => lift_page(d, &id, lift).into_any(),
            None => lift_list(d, lift).into_any(),
        })
    }
}

/// The last ten estimated maxes as a small line, or nothing with fewer than
/// two. The text beside it has the latest number.
fn sparkline(entries: &[HistoryEntry]) -> Option<impl IntoView + use<>> {
    let maxes: Vec<f32> = entries
        .iter()
        .map(|h| h.e1rm)
        .filter(|v| *v > 0.0)
        .collect();
    let shown = &maxes[maxes.len().saturating_sub(10)..];
    let xy = points(shown, (72.0, 28.0), 4.0)?;
    let (end_x, end_y) = *xy.last()?;
    Some(view! {
        <svg class="spark" viewBox="0 0 72 28" aria-hidden="true" focusable="false">
            <polyline points=join(&xy) />
            <circle cx=format!("{end_x:.1}") cy=format!("{end_y:.1}") r="3" />
        </svg>
    })
}

fn lift_list(d: &AppData, lift: RwSignal<Option<String>>) -> impl IntoView + use<> {
    let units = d.settings.units;
    let ids = logged_exercise_ids(&d.logs);
    let empty = ids
        .is_empty()
        .then(|| view! { <p class="muted">"Finish a workout to see your lifts here."</p> });
    let rows = ids
        .into_iter()
        .map(|id| {
            let entries = exercise_history(&d.logs, &id);
            let latest = entries.last().map(|h| e1rm_text(h, units)).unwrap_or_default();
            let count = match entries.len() {
                1 => "1 workout".to_string(),
                n => format!("{n} workouts"),
            };
            let trend = sparkline(&entries);
            view! {
                <li>
                    <button
                        class="lift"
                        on:click=move |_| {
                            lift.set(Some(id.clone()));
                            scroll_to_top();
                        }
                    >
                        <span class="lift-text">
                            <span class="lift-name">{name(&id)}</span>
                            <span class="muted">{if latest.is_empty() { count } else { format!("{latest} · {count}") }}</span>
                        </span>
                        {trend}
                        <Svg icon=Icon::ChevronRight />
                    </button>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="card">
            <h2>"Lifts"</h2>
            <p class="muted">"Most recently trained first. Estimated max uses your reps plus reps in reserve."</p>
            {empty}
            <ul class="lifts">{rows}</ul>
        </section>
    }
}

fn lift_page(d: &AppData, id: &str, lift: RwSignal<Option<String>>) -> impl IntoView + use<> {
    let sheet = expect_context::<ExerciseSheet>();
    let how = exercise(id).is_some().then(|| {
        let id = id.to_string();
        view! {
            <button class="small how-link" aria-haspopup="dialog" on:click=move |_| sheet.show(&id, None)>
                "How to do it"
            </button>
        }
    });
    let units = d.settings.units;
    let entries = exercise_history(&d.logs, id);
    let maxes: Vec<f32> = entries
        .iter()
        .map(|h| units.from_kg(h.e1rm))
        .filter(|v| *v > 0.0)
        .collect();
    let chart = line_chart(
        &maxes,
        match (maxes.first(), maxes.last()) {
            (Some(a), Some(b)) => format!(
                "Estimated max went from {} to {} {} over {} workouts.",
                fmt_kg(a.round()),
                fmt_kg(b.round()),
                units.weight(),
                maxes.len()
            ),
            _ => String::new(),
        },
    );
    // The Tag: the latest estimated max, or the latest best reps for
    // bodyweight work.
    let big = entries.last().map(|h| {
        if h.e1rm > 0.0 {
            view! {
                {units.fmt_whole(h.e1rm)}
                " "
                <small>{units.weight()}</small>
            }
            .into_any()
        } else {
            view! {
                {h.best.reps}
                " "
                <small>"reps"</small>
            }
            .into_any()
        }
    });
    let weighted = entries.last().is_some_and(|h| h.e1rm > 0.0);
    let records: Vec<(u8, Option<(f32, i64)>)> = RECORD_REPS
        .iter()
        .map(|&reps| (reps, best_for_reps(&d.logs, id, reps)))
        .collect();
    let records = records.iter().any(|(_, r)| r.is_some()).then(|| {
        let rows = records
            .into_iter()
            .map(|(reps, best)| {
                let label = if reps == 1 {
                    "1 rep".to_string()
                } else {
                    format!("{reps} reps")
                };
                let (weight, date) = match best {
                    Some((kg, ms)) => (units.text(kg), fmt_date(ms)),
                    None => ("–".to_string(), String::new()),
                };
                view! {
                    <li>
                        <span class="k">{label}</span>
                        <span class="v">{weight}</span>
                        <span class="muted">{date}</span>
                    </li>
                }
            })
            .collect_view();
        view! {
            <section class="card">
                <h3>"Best weights"</h3>
                <p class="muted">"The heaviest set with at least this many reps."</p>
                <ul class="records">{rows}</ul>
            </section>
        }
    });
    let history = entries
        .iter()
        .rev()
        .map(|h| {
            let best = match h.best.rir {
                Some(r) => format!("{} @ RIR {r}", fmt_set(&h.best, units)),
                None => fmt_set(&h.best, units),
            };
            view! {
                <li>
                    <span>{fmt_date(h.started_ms)}</span>
                    <span>{best}</span>
                    <span class="muted">{e1rm_text(h, units)}</span>
                </li>
            }
        })
        .collect_view();
    let count = match entries.len() {
        1 => "1 workout".to_string(),
        n => format!("{n} workouts"),
    };
    view! {
        <button class="small back-link" on:click=move |_| lift.set(None)>
            <Svg icon=Icon::ChevronDown />
            "All lifts"
        </button>
        <section class="lift-page">
            <div class="tag">
                <h2>{name(id)}</h2>
                <p class="tag-num">{big}</p>
                <p class="tag-sub">
                    {if weighted {
                        format!("Estimated max · {count}")
                    } else {
                        format!("Best set, latest workout · {count}")
                    }}
                </p>
            </div>
            {how}
        </section>
        {chart.map(|c| view! { <section class="card">{c}</section> })}
        {records}
        <section class="card">
            <h3>"History"</h3>
            <p class="muted">"Best set per workout."</p>
            <ul class="hist">{history}</ul>
        </section>
    }
}

/// The unit in a sentence: "Value in in" would read badly.
fn unit_word(m: Measure, units: Units) -> &'static str {
    match m.unit(units) {
        "in" => "inches",
        unit => unit,
    }
}

/// A typed measurement as stored, or what to enter instead.
pub fn read_measure(text: &str, m: Measure, units: Units) -> Result<f32, String> {
    text.trim()
        .replace(',', ".")
        .parse::<f32>()
        .map(|v| m.to_stored(v, units))
        .ok()
        .filter(|v| m.valid(*v))
        .ok_or_else(|| {
            format!(
                "Enter your {} in {}, like {}.",
                m.name().to_lowercase(),
                unit_word(m, units),
                match (m, units) {
                    (Measure::Bodyweight, Units::Metric) => "80.5",
                    (Measure::Bodyweight, Units::Imperial) => "177.5",
                    (_, Units::Metric) => "84",
                    (_, Units::Imperial) => "33",
                }
            )
        })
}

/// A typed year of birth, `None` when left empty, or what to enter instead.
pub fn read_birth_year(text: &str) -> Result<Option<u16>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let year = js_sys::Date::new_0().get_full_year();
    let likely = year.saturating_sub(100)..=year.saturating_sub(10);
    match text.parse::<u16>() {
        Ok(y) if likely.contains(&u32::from(y)) => Ok(Some(y)),
        _ => Err("Enter the year you were born, like 1990."),
    }
}

#[component]
fn Body() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let units = units(state);
    let measure = RwSignal::new(Measure::Bodyweight);
    let value = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let add = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = measure.get_untracked();
        match value.with_untracked(|text| read_measure(text, m, units.get_untracked())) {
            Ok(stored) => {
                state.update(|d| {
                    d.add_body(BodyEntry {
                        id: new_id(),
                        at_ms: now_ms(),
                        measure: m,
                        value: stored,
                        deleted: false,
                    })
                });
                value.set(String::new());
                error.set(None);
            }
            Err(why) => error.set(Some(why)),
        }
    };
    let cards = move || {
        state.with(|d| {
            let cards: Vec<_> = Measure::ALL
                .iter()
                .filter_map(|&m| {
                    let entries: Vec<BodyEntry> =
                        series(&d.body, m).into_iter().cloned().collect();
                    (!entries.is_empty()).then(|| view! { <MeasureCard measure=m entries /> })
                })
                .collect();
            if cards.is_empty() {
                view! {
                    <p class="muted body-empty">"Weigh in now and then, and the trend shows up here."</p>
                }
                .into_any()
            } else {
                cards.into_iter().collect_view().into_any()
            }
        })
    };
    view! {
        <form class="card body-form" on:submit=add>
            <h2>"Add a measurement"</h2>
            <div class="row">
                <label>
                    "Measure"
                    <select on:change:target=move |ev| {
                        let picked = Measure::ALL
                            .into_iter()
                            .find(|m| m.name() == ev.target().value());
                        if let Some(m) = picked {
                            measure.set(m);
                        }
                    }>
                        {Measure::ALL
                            .into_iter()
                            .map(|m| view! { <option value=m.name()>{m.name()}</option> })
                            .collect_view()}
                    </select>
                </label>
                <label>
                    {move || format!("Value in {}", unit_word(measure.get(), units.get()))}
                    <input
                        type="text"
                        inputmode="decimal"
                        autocomplete="off"
                        prop:value=move || value.get()
                        on:input:target=move |ev| value.set(ev.target().value())
                    />
                </label>
            </div>
            <p class="form-error" role="alert">{move || error.get()}</p>
            <button class="primary wide" type="submit">
                "Add"
            </button>
        </form>
        {cards}
        <AboutYou />
    }
}

/// Sex and year of birth: with the latest weigh-in they give a first weight
/// to try on a lift never done before. Saved as soon as they change.
#[component]
fn AboutYou() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let born = RwSignal::new(
        state.with_untracked(|d| d.settings.born.map(|y| y.to_string()).unwrap_or_default()),
    );
    let error = RwSignal::new(None::<String>);
    let units = units(state);
    let height = Height::new(state.with_untracked(|d| d.settings.height_cm));
    let save_height = move |()| {
        let unit = units.get_untracked();
        match height.read(unit) {
            Ok(cm) => {
                state.update(|d| d.settings.height_cm = cm);
                // What is being typed stays as it is.
                for other in Units::ALL.into_iter().filter(|u| *u != unit) {
                    height.show(cm, other);
                }
                error.set(None);
            }
            Err(why) => error.set(Some(why)),
        }
    };
    let save_born = move |_| match born.with_untracked(|text| read_birth_year(text)) {
        Ok(year) => {
            state.update(|d| d.settings.born = year);
            error.set(None);
        }
        Err(why) => error.set(Some(why.to_string())),
    };
    view! {
        <section class="card body-form about-you">
            <h2>"About you"</h2>
            <p class="muted">
                "With your latest bodyweight, these give a first weight to try on lifts you haven't done yet."
            </p>
            <div class="row">
                <label>
                    "Sex"
                    <select
                        prop:value=move || state.with(|d| d.settings.sex.map_or("", Sex::name))
                        on:change:target=move |ev| {
                            let sex = Sex::ALL.into_iter().find(|s| s.name() == ev.target().value());
                            state.update(|d| d.settings.sex = sex);
                        }
                    >
                        <option value="">"Not set"</option>
                        {Sex::ALL
                            .into_iter()
                            .map(|s| view! { <option value=s.name()>{s.name()}</option> })
                            .collect_view()}
                    </select>
                </label>
                <label>
                    "Year of birth"
                    <input
                        type="text"
                        inputmode="numeric"
                        autocomplete="bday-year"
                        maxlength="4"
                        prop:value=move || born.get()
                        on:input:target=move |ev| born.set(ev.target().value())
                        on:change=save_born
                    />
                </label>
            </div>
            <HeightField height on_change=save_height />
            <p class="form-error" aria-live="polite">{move || error.get()}</p>
        </section>
    }
}

/// One measurement: the latest value, the change, a chart and the entries.
#[component]
fn MeasureCard(measure: Measure, mut entries: Vec<BodyEntry>) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let units = state.with_untracked(|d| d.settings.units);
    let unit = measure.unit(units);
    for e in &mut entries {
        e.value = measure.from_stored(e.value, units);
    }
    let values: Vec<f32> = entries.iter().map(|e| e.value).collect();
    let (first, latest) = (&entries[0], &entries[entries.len() - 1]);
    let change = (entries.len() > 1).then(|| {
        let diff = ((latest.value - first.value) * 10.0).round() / 10.0;
        let sign = if diff > 0.0 {
            "+"
        } else if diff < 0.0 {
            "−"
        } else {
            ""
        };
        format!(
            "{sign}{} {unit} since {}",
            fmt_kg(diff.abs()),
            fmt_date(first.at_ms)
        )
    });
    let chart = line_chart(
        &values,
        format!(
            "{} went from {} to {} {unit} over {} entries.",
            measure.name(),
            fmt_kg(first.value),
            fmt_kg(latest.value),
            values.len()
        ),
    );
    // The entry waiting for a second tap to delete it.
    let sure = RwSignal::new(None::<String>);
    let rows = entries
        .iter()
        .rev()
        .map(|e| {
            let id = e.id.clone();
            let id_check = e.id.clone();
            let what = format!(" {} {unit}, {}", fmt_kg(e.value), fmt_date(e.at_ms));
            view! {
                <li>
                    <span>{fmt_date(e.at_ms)}</span>
                    <span>{format!("{} {unit}", fmt_kg(e.value))}</span>
                    <button
                        class="small"
                        on:click=move |_| {
                            if sure.get_untracked().as_deref() == Some(id.as_str()) {
                                state.update(|d| d.delete_body(&id));
                            } else {
                                sure.set(Some(id.clone()));
                            }
                        }
                    >
                        {move || {
                            if sure.with(|s| s.as_deref() == Some(id_check.as_str())) {
                                "Tap again to delete"
                            } else {
                                "Delete"
                            }
                        }}
                        <span class="sr-only">{what}</span>
                    </button>
                </li>
            }
        })
        .collect_view();
    if measure == Measure::Bodyweight {
        let since = change.unwrap_or_else(|| format!("First entry, {}", fmt_date(latest.at_ms)));
        return view! {
            <section class="measure">
                <div class="tag">
                    <h2>{measure.name()}</h2>
                    <p class="tag-num body-now">
                        <span class="v">{fmt_kg(latest.value)}</span>
                        " "
                        <small>{unit}</small>
                    </p>
                    <p class="tag-sub">{since}</p>
                </div>
                <div class="card">
                    {chart}
                    <ul class="hist body-hist">{rows}</ul>
                </div>
            </section>
        }
        .into_any();
    }
    view! {
        <section class="card measure">
            <h2>{measure.name()}</h2>
            <p class="body-now">
                <span class="v">{fmt_kg(latest.value)}</span>
                " "
                <small>{unit}</small>
            </p>
            {change.map(|c| view! { <p class="muted">{c}</p> })}
            {chart}
            <ul class="hist body-hist">{rows}</ul>
        </section>
    }
    .into_any()
}
