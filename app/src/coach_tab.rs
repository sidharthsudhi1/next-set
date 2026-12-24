//! Coach screen: chat with the AI coach, plus one-tap workout review and
//! weekly check-in. Replies are shown as plain text, never as HTML.

use crate::coach::{CHECKIN, Coach, Mode, REVIEW, configured};
use crate::icons::{Icon, Svg};
use crate::sheet::Sheet;
use crate::workout_tab::week_counts;
use crate::{Tab, fmt_date, local_week, now_ms, scroll_to_top, this_week};
use engine::catalog::{Muscle, exercise};
use engine::change::{Change, Preview, proposed, visible};
use engine::data::AppData;
use engine::memory::{Decision, Speaker};
use engine::notice::notices;
use engine::program::Session;
use engine::review::{Headline, diff, headline};
use engine::volume::{fmt_sets, plan_frequency};

/// Messages shown; older ones stay in the archive and the backup.
const SHOWN: usize = 60;
use leptos::{html::Textarea, prelude::*};
use std::collections::BTreeMap;

/// Coach text as paragraphs and bullet lists. Stray markdown bold is dropped.
fn formatted(text: &str) -> impl IntoView + use<> {
    let mut blocks: Vec<AnyView> = Vec::new();
    let mut bullets: Vec<String> = Vec::new();
    let flush = |bullets: &mut Vec<String>, blocks: &mut Vec<AnyView>| {
        if !bullets.is_empty() {
            let items = bullets
                .drain(..)
                .map(|b| view! { <li>{b}</li> })
                .collect_view();
            blocks.push(view! { <ul>{items}</ul> }.into_any());
        }
    };
    for line in text.replace("**", "").lines() {
        let line = line.trim();
        if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            bullets.push(item.to_string());
        } else {
            flush(&mut bullets, &mut blocks);
            if !line.is_empty() {
                blocks.push(view! { <p>{line.to_string()}</p> }.into_any());
            }
        }
    }
    flush(&mut bullets, &mut blocks);
    blocks
}

fn session_list(sessions: &[Session]) -> AnyView {
    if sessions.is_empty() {
        return view! { <p class="muted">"No sessions left this week."</p> }.into_any();
    }
    let items = sessions
        .iter()
        .map(|s| {
            let sets: u32 = s.exercises.iter().map(|pe| u32::from(pe.sets)).sum();
            let names: Vec<&str> = s
                .exercises
                .iter()
                .map(|pe| exercise(&pe.exercise_id).map_or("Unknown exercise", |e| e.name))
                .collect();
            view! {
                <li>
                    <span class="row-head">
                        <strong>{s.name.clone()}</strong>
                        <span class="muted">{format!("{} min · {sets} sets", s.minutes())}</span>
                    </span>
                    <span class="ex-list">{names.join(", ")}</span>
                </li>
            }
        })
        .collect_view();
    view! { <ul class="proposal-sessions">{items}</ul> }.into_any()
}

/// The proposal open in the review sheet.
#[derive(Clone)]
struct Picked {
    id: String,
    at_ms: i64,
    change: Change,
}

/// The one review sheet, shared by every proposal card.
#[derive(Clone, Copy)]
struct Review {
    open: RwSignal<bool>,
    picked: RwSignal<Option<Picked>>,
}

/// Where a change shows once it is made.
fn place(change: &Change) -> (&'static str, Tab) {
    match change {
        Change::Plan(_) | Change::Swap { .. } => ("Program", Tab::Program),
        _ => ("Today", Tab::Today),
    }
}

/// A change proposed for an earlier week has lapsed.
fn stale(change: &Change, at_ms: i64) -> bool {
    change.this_week_only() && local_week(at_ms) != local_week(now_ms())
}

/// Why a proposal can't be reviewed, if it can't.
fn blocked(change: &Change, at_ms: i64, p: &Preview) -> Option<&'static str> {
    if stale(change, at_ms) {
        Some("This was for an earlier week.")
    } else if !p.changes {
        Some("Your plan already matches this.")
    } else {
        None
    }
}

/// "a → b" in the numerals, read out as words.
fn nums(before: String, after: String, said: String) -> impl IntoView {
    view! {
        <span class="nums" aria-hidden="true">{format!("{before} → {after}")}</span>
        <span class="sr-only">{said}</span>
    }
}

/// "In:" or "Out:" and the names; a long list opens in place.
fn names_line(label: &'static str, names: Vec<String>, out: bool) -> AnyView {
    const SHOWN: usize = 4;
    let text = |list: &[String]| list.join(", ");
    let words = move |list: String| {
        if out {
            view! { <s>{list}</s> }.into_any()
        } else {
            view! { <span>{list}</span> }.into_any()
        }
    };
    if names.len() <= SHOWN {
        return view! {
            <p class="names">
                <span class="lab">{format!("{label}: ")}</span>
                {words(text(&names))}
            </p>
        }
        .into_any();
    }
    let more = names.len() - SHOWN;
    view! {
        <details class="names">
            <summary>
                <span class="lab">{format!("{label}: ")}</span>
                {words(format!("{}, and {more} more", text(&names[..SHOWN])))}
            </summary>
            <p>{words(text(&names))}</p>
        </details>
    }
    .into_any()
}

/// What differs, the once-a-week warning, the sets per muscle and the
/// sessions after the change.
fn review_details(change: &Change, p: &Preview) -> impl IntoView + use<> {
    let span = if change.this_week_only() {
        "left"
    } else {
        "a week"
    };
    let d = diff(&p.before, &p.after);
    let ex_name = |id: &String| exercise(id).map_or_else(|| id.clone(), |e| e.name.to_string());
    let mut items: Vec<AnyView> = Vec::new();
    if d.sessions_before != d.sessions_after
        || !d.sessions_in.is_empty()
        || !d.sessions_out.is_empty()
    {
        let count = (d.sessions_before != d.sessions_after).then(|| {
            nums(
                d.sessions_before.to_string(),
                d.sessions_after.to_string(),
                format!(": {} instead of {}", d.sessions_after, d.sessions_before),
            )
        });
        items.push(
            view! {
                <li>
                    <div class="row-head">
                        <b>{format!("Sessions {span}")}</b>
                        {count}
                    </div>
                    {(!d.sessions_out.is_empty()).then(|| names_line("Out", d.sessions_out.clone(), true))}
                    {(!d.sessions_in.is_empty()).then(|| names_line("In", d.sessions_in.clone(), false))}
                </li>
            }
            .into_any(),
        );
    }
    if !d.exercises_in.is_empty() || !d.exercises_out.is_empty() {
        let (ins, outs): (Vec<String>, Vec<String>) = (
            d.exercises_in.iter().map(ex_name).collect(),
            d.exercises_out.iter().map(ex_name).collect(),
        );
        let counts = format!("{} in · {} out", ins.len(), outs.len());
        items.push(
            view! {
                <li>
                    <div class="row-head">
                        <b>"Exercises"</b>
                        <span class="muted">{counts}</span>
                    </div>
                    {(!outs.is_empty()).then(|| names_line("Out", outs, true))}
                    {(!ins.is_empty()).then(|| names_line("In", ins, false))}
                </li>
            }
            .into_any(),
        );
    }
    if d.sets_before != d.sets_after {
        items.push(
            view! {
                <li>
                    <div class="row-head">
                        <b>{format!("Hard sets {span}")}</b>
                        {nums(
                            d.sets_before.to_string(),
                            d.sets_after.to_string(),
                            format!(": {} instead of {}", d.sets_after, d.sets_before),
                        )}
                    </div>
                </li>
            }
            .into_any(),
        );
    }
    if items.is_empty() {
        items.push(view! { <li>"The sessions stay the same."</li> }.into_any());
    }

    // A warning only where a muscle drops below twice a week.
    let (freq_before, freq_after) = (plan_frequency(&p.before), plan_frequency(&p.after));
    let times = |f: &BTreeMap<Muscle, u8>, m: Muscle| f.get(&m).copied().unwrap_or(0);
    let thin: Vec<&str> = p
        .sets
        .iter()
        .filter(|c| times(&freq_after, c.muscle) < 2 && times(&freq_before, c.muscle) >= 2)
        .map(|c| c.muscle.name())
        .collect();
    let warning = (!thin.is_empty()).then(|| {
        let who = match thin.as_slice() {
            [one] => format!("{one} drops"),
            [rest @ .., last] => format!("{} and {last} drop", rest.join(", ")),
            [] => String::new(),
        };
        view! { <p class="warn">{format!("{who} to once a week.")}</p> }
    });

    // Bars run from 0 to 20 sets, as on the Program tab.
    let scale = 20.0;
    let sets = (!p.sets.is_empty()).then(|| {
        let rows = p
            .sets
            .iter()
            .map(|c| {
                let f = times(&freq_after, c.muscle);
                let once = f < 2 && times(&freq_before, c.muscle) >= 2;
                let (before, after) = (fmt_sets(c.before), fmt_sets(c.after));
                view! {
                    <tr>
                        <td>{c.muscle.name()}</td>
                        <td>
                            <span class="vcell">
                                {nums(before.clone(), after.clone(), format!(": {after} sets, was {before}"))}
                                <span class="mini" aria-hidden="true">
                                    <i
                                        class:met={c.after >= c.target}
                                        style:width=format!("{:.0}%", (c.after / scale * 100.0).min(100.0))
                                    ></i>
                                    <b style:left=format!("{:.0}%", (c.target / scale * 100.0).min(100.0))></b>
                                </span>
                            </span>
                        </td>
                        <td class:thin=once>{format!("{f}x")}</td>
                    </tr>
                }
            })
            .collect_view();
        let title = if change.this_week_only() {
            "This week's sets per muscle"
        } else {
            "Weekly sets per muscle"
        };
        view! {
            <h4>{title}</h4>
            <table class="vol">
                <thead>
                    <tr>
                        <th>"Muscle"</th>
                        <th>"Sets"</th>
                        <th>"Sessions"</th>
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
            <p class="muted fine">"The tick marks the target."</p>
        }
    });

    view! {
        <h4>"What's different"</h4>
        <ul class="diff">{items}</ul>
        {warning}
        {sets}
        <details class="after">
            <summary>"Sessions after the change"</summary>
            {session_list(&p.after)}
        </details>
    }
}

/// The review sheet's contents: the change in full, then Dismiss and Apply.
#[component]
fn ReviewBody() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let review = expect_context::<Review>();
    move || {
        let Some(Picked { id, at_ms, change }) = review.picked.get() else {
            return ().into_any();
        };
        // Read once: the sheet closes on Apply, before the preview could change.
        let preview = state.with_untracked(|d| d.preview(&change, this_week()));
        let title = change.title();
        let p = match preview {
            Err(reason) => {
                return view! {
                    <h3 class="review-title">{title}</h3>
                    <p class="muted">{format!("This change can't be made now: {reason}.")}</p>
                }
                .into_any();
            }
            Ok(p) => p,
        };
        if let Some(text) = blocked(&change, at_ms, &p) {
            return view! {
                <h3 class="review-title">{title}</h3>
                <p class="muted">{text}</p>
            }
            .into_any();
        }
        let details = review_details(&change, &p);
        let (apply_id, dismiss_id) = (id.clone(), id);
        let apply = move |_| {
            state.update(|d| {
                let _ = d.apply_proposal(&apply_id, &change, this_week());
            });
            review.open.set(false);
        };
        let dismiss = move |_| {
            state.update(|d| d.coach.mark_dismissed(&dismiss_id));
            review.open.set(false);
        };
        view! {
            <h3 class="review-title">{title}</h3>
            <p class="review-summary">{p.summary.clone()}</p>
            {details}
            <div class="review-foot">
                <button on:click=dismiss>"Dismiss"</button>
                <button class="primary" on:click=apply>"Apply"</button>
            </div>
        }
        .into_any()
    }
}

/// A change the coach proposed, in the chat: its title, summary and state.
/// The details and Apply are in the review sheet.
#[component]
fn ProposalCard(id: String, at_ms: i64, change: Result<Change, String>) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let tab = expect_context::<RwSignal<Tab>>();
    let review = expect_context::<Review>();
    let change = match change {
        Ok(c) => c,
        Err(reason) => {
            return view! {
                <section class="card proposal">
                    <p class="muted">{format!("The coach suggested a change the app can't make: {reason}.")}</p>
                </section>
            }
            .into_any();
        }
    };
    let (label, target) = place(&change);
    let decision = {
        let id = id.clone();
        Memo::new(move |_| state.with(|d| d.coach.decision(&id)))
    };
    let can_undo = {
        let id = id.clone();
        Memo::new(move |_| state.with(|d| d.can_undo(&id)))
    };
    let preview = {
        let change = change.clone();
        Memo::new(move |_| state.with(|d| d.preview(&change, this_week())))
    };
    let title = change.title();
    let body = move || {
        let (id, change) = (id.clone(), change.clone());
        // The summary compares with the plan as it is now, so once the change
        // is made it would describe only what is left of it.
        let summary =
            matches!(decision.get(), Decision::Waiting | Decision::Dismissed).then(|| {
                preview
                    .get()
                    .ok()
                    .map(|p| view! { <p class="summary">{p.summary}</p> })
            });
        let state_view = match decision.get() {
            Decision::Applied => {
                let undo = can_undo.get().then(|| {
                    let id = id.clone();
                    view! {
                        <button on:click=move |_| state.update(|d| {
                            let _ = d.undo_proposal(&id);
                        })>"Undo"</button>
                    }
                });
                view! {
                    <p class="applied" role="status">{format!("Applied. See {label}.")}</p>
                    <div class="row">
                        <button on:click=move |_| {
                            tab.set(target);
                            scroll_to_top();
                        }>{format!("Open {label}")}</button>
                        {undo}
                    </div>
                }
                .into_any()
            }
            Decision::Undone => view! {
                <p class="status" role="status">"Undone. Your plan is back as it was."</p>
            }
            .into_any(),
            waiting => match preview.get() {
                Err(reason) => view! {
                    <p class="muted">{format!("The coach suggested a change that can't be made now: {reason}.")}</p>
                }
                .into_any(),
                Ok(p) => match blocked(&change, at_ms, &p) {
                    Some(text) => view! { <p class="muted">{text}</p> }.into_any(),
                    None => {
                        let open = move |_| {
                            review.picked.set(Some(Picked {
                                id: id.clone(),
                                at_ms,
                                change: change.clone(),
                            }));
                            review.open.set(true);
                        };
                        view! {
                            {(waiting == Decision::Dismissed)
                                .then(|| view! { <p class="status">"Dismissed."</p> })}
                            <div class="row">
                                <button class="primary" on:click=open>"Review"</button>
                            </div>
                        }
                        .into_any()
                    }
                },
            },
        };
        view! {
            {summary}
            {state_view}
        }
    };
    view! {
        <section class="card proposal">
            <h3>{title}</h3>
            {body}
        </section>
    }
    .into_any()
}

/// Which view of the Coach tab shows, and the dot on its tab. Provided by
/// the shell, so a tap on the Coach tab can return to the desk.
#[derive(Clone, Copy)]
pub struct CoachView {
    /// The chat view rather than the desk.
    pub chat: RwSignal<bool>,
    /// An answer or error arrived while another tab showed.
    pub dot: RwSignal<bool>,
}

fn scroll_to_end() {
    let height = document().body().map_or(0, |b| b.scroll_height());
    window().scroll_to_with_x_and_y(0.0, f64::from(height));
}

/// "today", "yesterday", a weekday within the week, or the date.
fn day_words(ms: i64) -> String {
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let midnight = |ms: i64| {
        let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
        d.set_hours(0);
        d.set_minutes(0);
        d.set_seconds(0);
        d.set_milliseconds(0);
        d.get_time()
    };
    let days = ((midnight(now_ms()) - midnight(ms)) / 86_400_000.0).round() as i64;
    match days {
        0 => "today".into(),
        1 => "yesterday".into(),
        2..=6 => {
            let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
            DAYS[d.get_day() as usize].into()
        }
        _ => fmt_date(ms),
    }
}

/// The three questions on the desk, each with what it will look at.
fn desk_rows(send: impl Fn(Mode, String) + Copy + Send + Sync + 'static) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let coach = expect_context::<Coach>();
    let lines = Memo::new(move |_| {
        state.with(|d| {
            let this_week = local_week(now_ms());
            let week = d.plan.as_ref().map_or_else(
                || "How this week is going, and what to adjust".to_string(),
                |_| {
                    let (done, planned) = week_counts(d, this_week);
                    format!("{done} of {planned} sessions done")
                },
            );
            let last = d
                .logs
                .iter()
                .max_by_key(|w| w.started_ms)
                .map(|w| format!("{}, {}", w.session_name, day_words(w.started_ms)));
            // The session Today puts first.
            let next = {
                let sessions = d.sessions_now(this_week);
                let i = if d
                    .week_plan_now(this_week)
                    .is_some_and(|w| !w.sessions.is_empty())
                {
                    0
                } else {
                    d.next_session.min(sessions.len().saturating_sub(1))
                };
                sessions
                    .get(i)
                    .map(|s| format!("{}, your next session", s.name))
            };
            (week, last, next)
        })
    });
    let row = move |title: &'static str,
                    line: Signal<String>,
                    off: Signal<bool>,
                    mode: Mode,
                    text: &'static str| {
        view! {
            <li>
                <button
                    class="job"
                    disabled=move || coach.busy.get() || off.get()
                    on:click=move |_| send(mode, text.into())
                >
                    <span class="job-text">
                        <b>{title}</b>
                        <span class="muted">{move || line.get()}</span>
                    </span>
                    <Svg icon=Icon::ChevronRight />
                </button>
            </li>
        }
    };
    view! {
        <ul class="jobs">
            {row(
                "Weekly check-in",
                Signal::derive(move || lines.with(|l| l.0.clone())),
                Signal::derive(|| false),
                Mode::Checkin,
                CHECKIN,
            )}
            {row(
                "Review my last workout",
                Signal::derive(move || {
                    lines.with(|l| l.1.clone().unwrap_or_else(|| "Log a workout first".into()))
                }),
                Signal::derive(move || lines.with(|l| l.1.is_none())),
                Mode::Review,
                REVIEW,
            )}
            {row(
                "Why these weights?",
                Signal::derive(move || {
                    lines.with(|l| l.2.clone().unwrap_or_else(|| "Set up your plan first".into()))
                }),
                Signal::derive(move || lines.with(|l| l.2.is_none())),
                Mode::Chat,
                "Why these weights for my next session?",
            )}
        </ul>
    }
}

/// What the training log shows is worth asking, each a question that sends at
/// once like the rows below it.
fn notice_rows(send: impl Fn(Mode, String) + Copy + Send + Sync + 'static) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let coach = expect_context::<Coach>();
    let list = Memo::new(move |_| state.with(|d| notices(d, now_ms(), this_week())));
    move || {
        let list = list.get();
        (!list.is_empty()).then(|| {
            let rows = list
                .into_iter()
                .map(|n| {
                    let question = n.question;
                    view! {
                        <li>
                            <button
                                class="job"
                                disabled=move || coach.busy.get()
                                on:click=move |_| send(Mode::Chat, question.clone())
                            >
                                <span class="job-text">
                                    <b>{n.title}</b>
                                    <span class="muted">{n.detail}</span>
                                </span>
                                <Svg icon=Icon::ChevronRight />
                            </button>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <h3 class="desk-head">"From your log"</h3>
                <ul class="jobs noticed">{rows}</ul>
            }
        })
    }
}

/// What the coach remembered with the reply sent at `at_ms`, each note with
/// a way to forget it.
fn remembered(at_ms: i64) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let notes = Memo::new(move |_| {
        state.with(|d| {
            d.coach
                .notes_from(at_ms)
                .map(|n| (n.id.clone(), n.text.clone()))
                .collect::<Vec<_>>()
        })
    });
    move || {
        notes
            .get()
            .into_iter()
            .map(|(id, text)| {
                view! {
                    <div class="remembered">
                        <span>{format!("Remembered: {text}")}</span>
                        <button
                            class="small"
                            aria-label=format!("Forget: {text}")
                            on:click=move |_| state.update(|d| d.coach.forget_note(&id, now_ms()))
                        >
                            "Forget"
                        </button>
                    </div>
                }
            })
            .collect_view()
    }
}

/// The big line of the Tag: a number that moves, or the change in words.
fn headline_view(h: Headline) -> AnyView {
    match h {
        Headline::Moves {
            before,
            after,
            unit,
        } => view! {
            <p class="tag-num big">
                <span aria-hidden="true">{format!("{before} → {after}")}</span>
                <small aria-hidden="true">{unit}</small>
                <span class="sr-only">{format!("{after} {unit}, was {before}")}</span>
            </p>
        }
        .into_any(),
        Headline::Words(w) => view! { <p class="tag-words big">{w}</p> }.into_any(),
    }
}

/// The desk's Tag: the newest proposal while it waits, or while it can be
/// undone. Older proposals never come back to it.
#[component]
fn DeskTag() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let tab = expect_context::<RwSignal<Tab>>();
    let review = expect_context::<Review>();
    let newest = Memo::new(move |_| {
        state.with(|d| {
            d.coach
                .chat
                .iter()
                .rev()
                .filter(|m| m.from == Speaker::Coach)
                .find_map(|m| proposed(&m.text).map(|c| (m.id.clone(), m.at_ms, c)))
        })
    });
    move || {
        let (id, at_ms, Ok(change)) = newest.get()? else {
            return None;
        };
        let week = this_week();
        let decision = state.with(|d| d.coach.decision(&id));
        let (label, target) = place(&change);
        match decision {
            Decision::Waiting | Decision::Dismissed if decision == Decision::Waiting => {
                let (p, h) = state.with(|d| {
                    let p = d.preview(&change, week).ok()?;
                    let h = headline(&change, &p, &d.settings);
                    Some((p, h))
                })?;
                if blocked(&change, at_ms, &p).is_some() {
                    return None;
                }
                let title = change.title();
                let open = move |_| {
                    review.picked.set(Some(Picked {
                        id: id.clone(),
                        at_ms,
                        change: change.clone(),
                    }));
                    review.open.set(true);
                };
                Some(
                    view! {
                        <section class="tag">
                            <h2>{title}</h2>
                            {headline_view(h)}
                            <p class="tag-sub">{p.summary}</p>
                            <button class="primary" on:click=open>"Review change"</button>
                        </section>
                    }
                    .into_any(),
                )
            }
            Decision::Applied => {
                // What the change did, measured from before it: Undo's snapshot.
                let h = state.with(|d| {
                    if !d.can_undo(&id) {
                        return None;
                    }
                    let mut before = d.clone();
                    before.undo_proposal(&id).ok()?;
                    let p = before.preview(&change, week).ok()?;
                    Some(headline(&change, &p, &before.settings))
                })?;
                let undo = move |_| {
                    state.update(|d| {
                        let _ = d.undo_proposal(&id);
                    })
                };
                Some(
                    view! {
                        <section class="tag">
                            <h2>"Applied"</h2>
                            {headline_view(h)}
                            <p class="tag-sub" role="status">{format!("See it on {label}.")}</p>
                            <div class="tag-do">
                                <button class="primary" on:click=move |_| {
                                    tab.set(target);
                                    scroll_to_top();
                                }>{format!("Open {label}")}</button>
                                <button on:click=undo>"Undo"</button>
                            </div>
                        </section>
                    }
                    .into_any(),
                )
            }
            _ => None,
        }
    }
}

/// The last question and the start of its answer, or the step the coach is
/// on, or what went wrong; the explainer before the first question.
#[component]
fn LastChat() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let coach = expect_context::<Coach>();
    let view_ = expect_context::<CoachView>();
    let last = Memo::new(move |_| {
        state.with(|d| {
            let chat = &d.coach.chat;
            let i = chat.iter().rposition(|m| m.from == Speaker::Athlete)?;
            let reply = chat[i + 1..]
                .iter()
                .find(|m| m.from == Speaker::Coach)
                .map(|m| visible(&m.text));
            Some((chat[i].id.clone(), chat[i].text.clone(), reply))
        })
    });
    move || {
        let Some((id, asked, reply)) = last.get() else {
            return view! {
                <section class="card coach-head">
                    <div class="coach-title">
                        <span class="badge-ico small coach-ico">
                            <Svg icon=Icon::Message />
                        </span>
                        <div>
                            <h2>"Coach"</h2>
                            <p class="muted">
                                "Sees your plan, workouts and past chats. Tell it when your week changes, and it suggests new sessions for you to apply."
                            </p>
                        </div>
                    </div>
                </section>
            }
            .into_any();
        };
        let error = move || {
            coach
                .errors
                .with(|e| e.iter().find(|(m, _)| *m == id).map(|(_, t)| t.clone()))
        };
        let answer = move || {
            if let Some(label) = coach.progress.get() {
                return view! { <p class="said coach live">{label}</p> }.into_any();
            }
            if let Some(text) = error() {
                return view! { <p class="said error">{text}</p> }.into_any();
            }
            match reply.clone().filter(|r| !r.is_empty()) {
                Some(r) => view! { <p class="said coach">{r}</p> }.into_any(),
                None if coach.busy.get() => {
                    view! { <p class="said coach live">"Thinking…"</p> }.into_any()
                }
                None => ().into_any(),
            }
        };
        view! {
            <h2 class="sr-only">"Coach"</h2>
            <section class="last">
                <h3>"Last conversation"</h3>
                <p class="said you">{format!("You: {asked}")}</p>
                {answer}
                <button class="small" on:click=move |_| view_.chat.set(true)>
                    "Open chat"
                    <Svg icon=Icon::ChevronRight />
                </button>
            </section>
        }
        .into_any()
    }
}

/// Asks for the access code. Shared by the Coach tab and Settings.
#[component]
pub fn CodeForm() -> impl IntoView {
    let coach = expect_context::<Coach>();
    let input = NodeRef::<leptos::html::Input>::new();
    view! {
        <section class="card">
            <h2 class="card-title">
                <Svg icon=Icon::Shield />
                "Coach access"
            </h2>
            <p>
                "Enter the access code you set on your coach server. It unlocks the coach and your encrypted cloud backup. It stays on this phone and is never part of a backup."
            </p>
            <form
                class="code-form"
                on:submit=move |ev| {
                    ev.prevent_default();
                    if let Some(el) = input.get() {
                        coach.save_code(&el.value());
                    }
                }
            >
                <label>
                    "Access code"
                    <input type="password" autocomplete="off" node_ref=input />
                </label>
                <button class="primary" type="submit">
                    "Save code"
                </button>
            </form>
        </section>
    }
}

#[component]
pub fn CoachTab() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let coach = expect_context::<Coach>();
    if !configured() {
        return view! {
            <section class="card empty">
                <span class="empty-ico">
                    <Svg icon=Icon::Message />
                </span>
                <p>"The coach isn't set up in this build of the app."</p>
            </section>
        }
        .into_any();
    }

    let review = Review {
        open: RwSignal::new(false),
        picked: RwSignal::new(None),
    };
    provide_context(review);
    let question = RwSignal::new(String::new());
    let field = NodeRef::<Textarea>::new();
    let view = expect_context::<CoachView>();
    let send = move |mode: Mode, text: String| {
        coach.ask(mode, &text, state);
        if !view.chat.get_untracked() {
            view.chat.set(true);
        }
        if mode == Mode::Chat {
            question.set(String::new());
            if let Some(el) = field.get() {
                el.set_value("");
            }
        }
    };
    // The saved chat, re-read only when it changes (not on every logged set).
    let saved = Memo::new(move |_| {
        state.with(|d| {
            let chat = &d.coach.chat;
            chat[chat.len().saturating_sub(SHOWN)..].to_vec()
        })
    });
    // Saved messages re-render when the chat changes, not on every streamed word.
    let chat = move || {
        let errors = coach.errors.get();
        let mut out: Vec<AnyView> = Vec::new();
        for m in saved.get() {
            match m.from {
                Speaker::Athlete => {
                    out.push(view! { <div class="bubble user">{m.text.clone()}</div> }.into_any())
                }
                Speaker::Coach => {
                    let shown = visible(&m.text);
                    if !shown.is_empty() {
                        out.push(
                            view! { <div class="bubble coach">{formatted(&shown)}</div> }
                                .into_any(),
                        );
                    }
                    if let Some(change) = proposed(&m.text) {
                        out.push(
                            view! { <ProposalCard id=m.id.clone() at_ms=m.at_ms change /> }
                                .into_any(),
                        );
                    }
                    out.push(remembered(m.at_ms).into_any());
                }
            }
            for (_, text) in errors.iter().filter(|(id, _)| *id == m.id) {
                out.push(
                    view! { <div class="bubble error" role="alert">{text.clone()}</div> }
                        .into_any(),
                );
            }
        }
        out
    };
    // The last question, once the coach has stopped without an answer: after an
    // error, Stop, or the app closing on it.
    let unanswered = move || {
        if coach.busy.get() {
            return None;
        }
        let id = saved.with(|c| {
            c.last()
                .filter(|m| m.from == Speaker::Athlete)
                .map(|m| m.id.clone())
        })?;
        let failed = coach.errors.with(|e| e.iter().any(|(m, _)| *m == id));
        Some(view! {
            <div class="unanswered">
                {(!failed).then(|| view! { <span class="muted">"No answer yet."</span> })}
                <button class="small" on:click=move |_| coach.retry(state)>
                    "Try again"
                </button>
            </div>
        })
    };
    let streaming = move || {
        if let Some(label) = coach.progress.get() {
            return Some(
                view! {
                    <div class="working">
                        <div class="bubble coach thinking">{label}</div>
                        <button class="small" on:click=move |_| coach.stop()>
                            "Stop"
                        </button>
                    </div>
                }
                .into_any(),
            );
        }
        coach.pending.get().map(|t| {
            let shown = visible(&t);
            if shown.is_empty() {
                view! { <div class="bubble coach thinking">"Thinking…"</div> }.into_any()
            } else {
                view! { <div class="bubble coach">{formatted(&shown)}</div> }.into_any()
            }
        })
    };

    // The chat view opens scrolled to the end, and follows each new message.
    Effect::new(move |_| {
        if !view.chat.get() {
            return;
        }
        saved.track();
        coach.progress.track();
        coach.pending.track();
        coach.errors.track();
        request_animation_frame(scroll_to_end);
    });
    let ask_form = move || {
        view! {
            <form
                class="ask"
                on:submit=move |ev| {
                    ev.prevent_default();
                    send(Mode::Chat, question.get_untracked());
                }
            >
                <label class="sr-only" for="coach-question">
                    "Your question"
                </label>
                <textarea
                    id="coach-question"
                    rows="2"
                    maxlength="2000"
                    placeholder="Ask, or tell the coach how your week looks…"
                    node_ref=field
                    prop:value=move || question.get_untracked()
                    on:input:target=move |ev| question.set(ev.target().value())
                ></textarea>
                <button
                    class="primary"
                    type="submit"
                    disabled=move || coach.busy.get() || question.with(|q| q.trim().is_empty())
                >
                    "Send"
                </button>
            </form>
            <p class="muted fine">
                "Your question, plan and recent workouts go to the coach service (DeepInfra) to answer. Not medical advice."
            </p>
        }
    };
    let chat_view = move || {
        view! {
            <div class="chat-top">
                <button class="small back" on:click=move |_| {
                    view.chat.set(false);
                    scroll_to_top();
                }>
                    <Svg icon=Icon::ChevronLeft />
                    "Coach"
                </button>
                <h2>"Chat"</h2>
            </div>
            <div class="chat" role="log" aria-live="polite" aria-busy=move || coach.busy.get().to_string()>
                {chat}
                {streaming}
                {unanswered}
            </div>
            {ask_form()}
        }
    };
    let desk_view = move || {
        view! {
            <div class="desk">
                <DeskTag />
                {notice_rows(send)}
                <h3 class="desk-head">"Ask the coach"</h3>
                {desk_rows(send)}
                {ask_form()}
                <LastChat />
                <div class="coach-foot">
                    <button class="small" on:click=move |_| coach.forget_code()>
                        "Forget access code"
                    </button>
                </div>
            </div>
        }
    };

    view! {
        <Show when=move || coach.code.get().is_some() fallback=|| view! { <CodeForm /> }>
            {move || if view.chat.get() { chat_view().into_any() } else { desk_view().into_any() }}
            <Sheet open=review.open title="Review change" class="review">
                <ReviewBody />
            </Sheet>
        </Show>
    }
    .into_any()
}
