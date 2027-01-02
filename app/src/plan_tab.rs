//! Program screen: the training block, the settings form, the generated week
//! (with swaps that last), and the rules behind it.

use crate::body_map::share_map;
use crate::coach::new_id;
use crate::exercise_sheet::ExerciseSheet;
use crate::height::{Height, HeightField};
use crate::icons::{Icon, Svg};
use crate::progress_tab::{read_birth_year, read_measure};
use crate::sheet::Sheet;
use crate::units::{UnitsPicker, units};
use crate::workout_tab::gear;
use crate::{fmt_length, local_week, now_ms};
use engine::aim::Aim;
use engine::block::{BLOCK_WEEKS, DELOAD_ADVICE};
use engine::body::{BodyEntry, Measure, series};
use engine::catalog::{CATALOG, Equipment, Joint, Muscle, alternatives, exercise, strains};
use engine::data::AppData;
use engine::program::{FOCUS_EXTRA, Plan, Settings, Split, fmt_rest, generate};
use engine::standards::Sex;
use engine::volume::{fmt_sets, plan_frequency, plan_volume, session_volume, sets};
use leptos::prelude::*;

/// "Build muscle · 4 days · 60 min · 10 sets per muscle", plus focus muscles
/// and spared joints when there are any.
fn describe(s: &Settings) -> String {
    let goal = s.aim().name();
    let split = if s.split == Split::Auto {
        String::new()
    } else {
        format!(" · {}", s.split.name())
    };
    let mut out = format!(
        "{goal}{split} · {} days · {} min · {} sets per muscle",
        s.days, s.session_minutes, s.weekly_sets
    );
    if !s.focus.is_empty() {
        let names: Vec<&str> = s.focus.iter().map(|m| m.name()).collect();
        out.push_str(&format!(" · focus: {}", names.join(", ")));
    }
    if !s.spare.is_empty() {
        let names: Vec<&str> = s.spare.iter().map(|j| j.name()).collect();
        out.push_str(&format!(" · sparing: {}", names.join(", ")));
    }
    out
}

/// Names of the exercises the spared joints leave out.
fn left_out(spare: &[Joint]) -> Vec<&'static str> {
    CATALOG
        .iter()
        .filter(|e| strains(e.id).iter().any(|j| spare.contains(j)))
        .map(|e| e.name)
        .collect()
}

/// The value of a goal's option.
fn aim_value(aim: Aim) -> &'static str {
    match aim {
        Aim::BuildMuscle => "hypertrophy",
        Aim::GetStronger => "strength",
        Aim::LoseWeight => "lose-weight",
        Aim::ToneUp => "tone-up",
    }
}

fn name(id: &str) -> &'static str {
    exercise(id).map_or("Unknown exercise", |e| e.name)
}

#[component]
pub fn PlanTab() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let form = RwSignal::new(state.with_untracked(|d| d.settings.clone()));
    let has_plan = Memo::new(move |_| state.with(|d| d.plan.is_some()));
    // Once there is a plan, the form folds away so the plan comes first.
    let open = RwSignal::new(!has_plan.get_untracked());
    // Asked before the first plan only; after that they live in Settings and
    // Progress. A weigh-in already stored isn't asked for again.
    let units = units(state);
    let weighed =
        Memo::new(move |_| state.with(|d| !series(&d.body, Measure::Bodyweight).is_empty()));
    let born =
        RwSignal::new(form.with_untracked(|f| f.born.map(|y| y.to_string()).unwrap_or_default()));
    let bodyweight = RwSignal::new(String::new());
    let height = Height::new(form.with_untracked(|f| f.height_cm));
    let losing = Memo::new(move |_| form.with(|f| f.aim() == Aim::LoseWeight));
    let error = RwSignal::new(None::<String>);
    let make_plan = move |_| {
        let mut settings = form.get_untracked();
        let first = !has_plan.get_untracked();
        let mut weigh_in = None;
        if first {
            match born.with_untracked(|text| read_birth_year(text)) {
                Ok(year) => settings.born = year,
                Err(why) => return error.set(Some(why.to_string())),
            }
            let text = bodyweight.get_untracked();
            if !weighed.get_untracked() && !text.trim().is_empty() {
                match read_measure(&text, Measure::Bodyweight, units.get_untracked()) {
                    Ok(stored) => weigh_in = Some(stored),
                    Err(why) => return error.set(Some(why)),
                }
            }
            if losing.get_untracked() {
                match height.read(units.get_untracked()) {
                    Ok(cm) => settings.height_cm = cm,
                    Err(why) => return error.set(Some(why)),
                }
            }
        }
        error.set(None);
        state.update(|d| {
            // These change outside this form, so keep the latest.
            settings.swaps = d.settings.swaps.clone();
            settings.units = d.settings.units;
            if !first {
                settings.sex = d.settings.sex;
                settings.born = d.settings.born;
                settings.height_cm = d.settings.height_cm;
            }
            if let Some(value) = weigh_in {
                d.add_body(BodyEntry {
                    id: new_id(),
                    at_ms: now_ms(),
                    measure: Measure::Bodyweight,
                    value,
                    deleted: false,
                });
            }
            let mut plan = generate(&settings);
            // A new plan starts a new training block.
            plan.start_week = local_week(now_ms());
            d.settings = settings;
            d.plan = Some(plan);
            d.next_session = 0;
        });
        open.set(false);
    };
    let initial = form.get_untracked();
    // Equipment, sets, focus and joints fold away: the defaults suit most.
    let more = RwSignal::new(false);
    let swapping = RwSignal::new(None::<String>);
    let swap_open = RwSignal::new(false);

    // A checkbox per option, kept in step with a list in the form.
    fn toggle<T: Copy + PartialEq + Send + Sync + 'static>(
        form: RwSignal<Settings>,
        list: fn(&mut Settings) -> &mut Vec<T>,
        item: T,
        on: bool,
    ) {
        form.update(|f| {
            let l = list(f);
            l.retain(|x| *x != item);
            if on {
                l.push(item);
            }
        });
    }

    view! {
        <BlockCard />
        <Show when=move || !has_plan.get()>
            <section class="plan-tag">
                <div class="tag">
                    <h2>"Your plan"</h2>
                    <p class="tag-num">
                        {move || form.with(|f| f.days)}
                        " "
                        <small>"days a week"</small>
                    </p>
                    <p class="tag-sub">
                        {move || {
                            form.with(|f| {
                                let goal = f.aim().name();
                                format!("{goal} · {} min · {}-week blocks", f.session_minutes, f.block_weeks)
                            })
                        }}
                    </p>
                </div>
            </section>
        </Show>
        <section class="card setup">
            <div class="setup-head">
                // On first run the Tag above names the plan; the heading stays for screen readers.
                <h2 class:sr-only=move || !has_plan.get()>"Your setup"</h2>
                <Show when=move || has_plan.get()>
                    <button
                        class="small"
                        aria-expanded=move || open.get().to_string()
                        aria-controls="setup-form"
                        on:click=move |_| open.update(|o| *o = !*o)
                    >
                        {move || if open.get() { "Hide" } else { "Edit" }}
                    </button>
                </Show>
            </div>
            <Show when=move || !open.get()>
                <p class="muted setup-meta">{move || state.with(|d| describe(&d.settings))}</p>
            </Show>
            <div id="setup-form" hidden=move || !open.get()>
            <Show when=move || !has_plan.get()>
                <div class="units">
                    <span aria-hidden="true">"Units"</span>
                    <UnitsPicker />
                </div>
            </Show>
            <label>
                "Goal"
                <select on:change:target=move |ev| {
                    let value = ev.target().value();
                    if let Some(aim) = Aim::ALL.into_iter().find(|&a| aim_value(a) == value) {
                        form.update(|f| f.set_aim(aim));
                    }
                }>
                    {Aim::ALL
                        .into_iter()
                        .map(|a| {
                            view! {
                                <option value=aim_value(a) selected=initial.aim() == a>
                                    {a.name()}
                                </option>
                            }
                        })
                        .collect_view()}
                </select>
            </label>
            <p class="muted hint goal-hint" aria-live="polite">
                {move || form.with(|f| f.aim().hint())}
            </p>
            <label>
                "Split"
                <select
                    prop:value=move || form.with(|f| format!("{:?}", f.split))
                    on:change:target=move |ev| {
                        let value = ev.target().value();
                        if let Some(split) = Split::ALL.into_iter().find(|s| format!("{s:?}") == value) {
                            // Days the split isn't laid out for move to the closest it is.
                            form.update(|f| {
                                f.split = split;
                                f.days = split.nearest_days(f.days);
                            });
                        }
                    }
                >
                    {Split::ALL
                        .into_iter()
                        .map(|s| {
                            view! {
                                <option value=format!("{s:?}") selected=initial.split == s>
                                    {s.name()}
                                </option>
                            }
                        })
                        .collect_view()}
                </select>
            </label>
            <p class="muted split-about">{move || form.with(|f| f.split.about())}</p>
            <label class="half">
                "Days per week"
                <select
                    prop:value=move || form.with(|f| f.days.to_string())
                    on:change:target=move |ev| {
                        if let Ok(days) = ev.target().value().parse() {
                            form.update(|f| f.days = days);
                        }
                    }
                >
                    {(2..=6u8)
                        .map(|n| {
                            view! {
                                <option
                                    value=n.to_string()
                                    selected=initial.days == n
                                    disabled=move || form.with(|f| !f.split.fits(n))
                                >
                                    {n}
                                </option>
                            }
                        })
                        .collect_view()}
                </select>
            </label>
            <label class="half">
                "Session length"
                <select on:change:target=move |ev| {
                    if let Ok(minutes) = ev.target().value().parse() {
                        form.update(|f| f.session_minutes = minutes);
                    }
                }>
                    {[45u16, 60, 75, 90]
                        .into_iter()
                        .map(|m| {
                            view! {
                                <option value=m.to_string() selected=initial.session_minutes == m>
                                    {format!("{m} min")}
                                </option>
                            }
                        })
                        .collect_view()}
                </select>
            </label>
            <label>
                "Training block"
                <select on:change:target=move |ev| {
                    if let Ok(weeks) = ev.target().value().parse() {
                        form.update(|f| f.block_weeks = weeks);
                    }
                }>
                    {BLOCK_WEEKS
                        .into_iter()
                        .map(|n| {
                            view! {
                                <option value=n.to_string() selected=initial.block_weeks == n>
                                    {format!("{n} weeks, the last a deload")}
                                </option>
                            }
                        })
                        .collect_view()}
                </select>
            </label>
            <button
                type="button"
                class="more-toggle"
                aria-expanded=move || more.get().to_string()
                aria-controls="more-options"
                on:click=move |_| more.update(|m| *m = !*m)
            >
                <span>"More options"</span>
                <Svg icon=Icon::ChevronDown />
            </button>
            <div id="more-options" hidden=move || !more.get()>
            <label>
                {move || format!("Weekly hard sets per muscle: {}", form.with(|f| f.weekly_sets))}
                <input
                    type="range"
                    min="10"
                    max="20"
                    step="1"
                    value=initial.weekly_sets.to_string()
                    on:input:target=move |ev| {
                        if let Ok(n) = ev.target().value().parse() {
                            form.update(|f| f.weekly_sets = n);
                        }
                    }
                />
            </label>
            <fieldset class="checks">
                <legend>"Equipment you have"</legend>
                {Equipment::ALL
                    .into_iter()
                    .map(|eq| {
                        view! {
                            <label>
                                <input
                                    type="checkbox"
                                    checked=initial.equipment.contains(&eq)
                                    on:change:target=move |ev| {
                                        toggle(form, |f| &mut f.equipment, eq, ev.target().checked())
                                    }
                                />
                                {eq.name()}
                            </label>
                        }
                    })
                    .collect_view()}
            </fieldset>
            <fieldset class="checks" aria-describedby="focus-hint">
                <legend>"Focus muscles"</legend>
                <p class="muted hint" id="focus-hint">
                    {format!("Each gets {FOCUS_EXTRA} more hard sets a week, up to 20, and comes first when time runs short.")}
                </p>
                {Muscle::ALL
                    .into_iter()
                    .map(|m| {
                        view! {
                            <label>
                                <input
                                    type="checkbox"
                                    checked=initial.focus.contains(&m)
                                    on:change:target=move |ev| {
                                        toggle(form, |f| &mut f.focus, m, ev.target().checked())
                                    }
                                />
                                {m.name()}
                            </label>
                        }
                    })
                    .collect_view()}
            </fieldset>
            <fieldset class="checks" aria-describedby="spare-hint">
                <legend>"Joints to spare"</legend>
                <p class="muted hint" id="spare-hint" aria-live="polite">
                    {move || {
                        let out = form.with(|f| left_out(&f.spare));
                        if out.is_empty() {
                            "Leaves out the exercises that load a joint most.".to_string()
                        } else {
                            format!("Leaves out: {}.", out.join(", "))
                        }
                    }}
                </p>
                {Joint::ALL
                    .into_iter()
                    .map(|j| {
                        view! {
                            <label>
                                <input
                                    type="checkbox"
                                    checked=initial.spare.contains(&j)
                                    on:change:target=move |ev| {
                                        toggle(form, |f| &mut f.spare, j, ev.target().checked())
                                    }
                                />
                                {j.name()}
                            </label>
                        }
                    })
                    .collect_view()}
            </fieldset>
            </div>
            <Show when=move || !has_plan.get()>
                <section class="body-form starting">
                    <h3>"Your starting weights (optional)"</h3>
                    <p class="muted">"These give a first weight to try on each lift."</p>
                    <div class="row">
                        <label>
                            "Sex"
                            <select
                                prop:value=move || form.with(|f| f.sex.map_or("", Sex::name))
                                on:change:target=move |ev| {
                                    let sex = Sex::ALL.into_iter().find(|s| s.name() == ev.target().value());
                                    form.update(|f| f.sex = sex);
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
                            />
                        </label>
                    </div>
                    <Show when=move || !weighed.get()>
                        <div class="row">
                            <label>
                                {move || format!("Bodyweight in {}", units.get().weight())}
                                <input
                                    type="text"
                                    inputmode="decimal"
                                    autocomplete="off"
                                    prop:value=move || bodyweight.get()
                                    on:input:target=move |ev| bodyweight.set(ev.target().value())
                                />
                            </label>
                        </div>
                    </Show>
                    <Show when=move || losing.get()>
                        <HeightField height />
                    </Show>
                </section>
            </Show>
            <YourSwaps />
            <p class="form-error" role="alert">{move || error.get()}</p>
            <button class="primary wide" on:click=make_plan>
                "Make my plan"
            </button>
            </div>
        </section>
        {move || {
            state.with(|d| {
                d.plan.clone().map(|plan| {
                    view! { <PlanView plan settings=d.settings.clone() swapping swap_open /> }
                })
            })
        }}
        <Rules />
        <Sheet open=swap_open title="Swap exercise">
            <SwapMenu swapping swap_open />
        </Sheet>
    }
}

/// "Week 3 of 6", the weeks as a strip, and a way to move the deload.
#[component]
fn BlockCard() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    move || {
        let this_week = local_week(now_ms());
        let b = state.with(|d| d.block(this_week))?;
        let changed = state.with(|d| d.week_plan_now(this_week).is_some());
        let deload = b.deload();
        let weeks = (1..=b.weeks)
            .map(|w| {
                view! {
                    <li class:done={w < b.week} class:now={w == b.week} class:deload={w == b.weeks}></li>
                }
            })
            .collect_view();
        let (title, sub, text, action) = if deload {
            (
                "Deload week",
                "Recover, then a new block".to_string(),
                DELOAD_ADVICE.to_string(),
                "Skip it and start a new block",
            )
        } else {
            (
                "Training week",
                format!("Week {} is the deload", b.weeks),
                "The deload halves the sets and takes about 10% off the weights, so fatigue drops before the next block."
                    .to_string(),
                "Deload this week",
            )
        };
        let sure = RwSignal::new(false);
        let act = move |_| {
            if !sure.get_untracked() {
                sure.set(true);
                return;
            }
            state.update(|d| {
                if deload {
                    d.new_block(this_week);
                } else {
                    d.deload_now(this_week);
                }
            });
        };
        Some(view! {
            <section class="block">
                <div class="tag">
                    <h2>{title}</h2>
                    <p class="tag-num">
                        {b.week}
                        " "
                        <small>{format!("of {}", b.weeks)}</small>
                    </p>
                    <p class="tag-sub">{sub}</p>
                </div>
                <ol class="block-weeks" aria-hidden="true">{weeks}</ol>
                <p class="muted">{text}</p>
                {changed.then(|| view! {
                    <p class="muted">"The coach changed the rest of this week: Today shows those sessions."</p>
                })}
                <button class="wide" on:click=act>
                    {move || if sure.get() { "Tap again to confirm" } else { action }}
                </button>
            </section>
        })
    }
}

/// Swaps made for good, each with a way to forget it.
#[component]
fn YourSwaps() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    move || {
        let swaps: Vec<(String, String)> = state.with(|d| {
            d.settings
                .swaps
                .iter()
                .map(|(a, b)| (a.clone(), b.clone()))
                .collect()
        });
        (!swaps.is_empty()).then(|| {
            let rows = swaps
                .into_iter()
                .map(|(from, to)| {
                    let label = format!("{} instead of {}", name(&to), name(&from));
                    view! {
                        <li>
                            <span>{label.clone()}</span>
                            <button
                                class="small"
                                aria-label=format!("Forget swap: {label}")
                                on:click=move |_| state.update(|d| {
                                    d.settings.swaps.remove(&from);
                                })
                            >
                                "Forget"
                            </button>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <div class="swaps">
                    <h3>"Your swaps"</h3>
                    <p class="muted hint">"New plans keep these. A forgotten swap leaves your next plan free to choose."</p>
                    <ul>{rows}</ul>
                </div>
            }
        })
    }
}

/// Exercises that can replace the chosen one in the plan for good.
#[component]
fn SwapMenu(swapping: RwSignal<Option<String>>, swap_open: RwSignal<bool>) -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let Some(id) = swapping.get_untracked() else {
        return ().into_any();
    };
    let options = state.with_untracked(|d| {
        alternatives(&id, &d.settings.equipment)
            .into_iter()
            .filter(|e| d.settings.allows(e))
            .collect::<Vec<_>>()
    });
    let none = options.is_empty().then(|| {
        view! { <p class="muted">"No other exercise for this movement suits your equipment and joints."</p> }
    });
    let options = options
        .into_iter()
        .map(|alt| {
            let from = id.clone();
            view! {
                <button
                    class="option"
                    on:click=move |_| {
                        state.update(|d| d.swap_in_plan(&from, alt.id));
                        swap_open.set(false);
                    }
                >
                    <strong>{alt.name}</strong>
                    <span class="muted">{gear(alt)}</span>
                </button>
            }
        })
        .collect_view();
    view! {
        <h3 class="menu-title">{name(&id)}</h3>
        <p class="muted">"Replaces it in every session, and in plans made later."</p>
        {none}
        <div class="options">{options}</div>
    }
    .into_any()
}

#[component]
fn PlanView(
    plan: Plan,
    settings: Settings,
    swapping: RwSignal<Option<String>>,
    swap_open: RwSignal<bool>,
) -> impl IntoView {
    let sheet = expect_context::<ExerciseSheet>();
    let volume = plan_volume(&plan.sessions);
    let frequency = plan_frequency(&plan.sessions);
    let warnings = if plan.warnings.is_empty() {
        let text = if settings.focus.is_empty() {
            format!(
                "Every muscle gets {} or more hard sets, at least twice a week.",
                fmt_sets(f32::from(settings.weekly_sets))
            )
        } else {
            "Every muscle meets its target, focus muscles included, at least twice a week."
                .to_string()
        };
        view! {
            <div class="good">
                <Svg icon=Icon::Check />
                {text}
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="warn">
                <strong>
                    <Svg icon=Icon::Alert />
                    "This plan falls short on:"
                </strong>
                <ul>{plan.warnings.iter().map(|w| view! { <li>{w.clone()}</li> }).collect_view()}</ul>
            </div>
        }
        .into_any()
    };
    let sessions = plan
        .sessions
        .iter()
        .map(|s| {
            let rows = s
                .exercises
                .iter()
                .map(|pe| {
                    let ex = exercise(&pe.exercise_id);
                    let ex_name = name(&pe.exercise_id);
                    let muscle = ex.map(|e| view! { <span class="ex-muscle">{e.primary.name()}</span> });
                    let dose = format!(
                        "{} × {}–{} · RIR {}–{} · rest {}",
                        pe.sets,
                        pe.rep_min,
                        pe.rep_max,
                        pe.rir_min,
                        pe.rir_max,
                        fmt_rest(pe.rest_s)
                    );
                    let id = pe.exercise_id.clone();
                    let planned = pe.clone();
                    view! {
                        <li>
                            <button
                                class="ex-open"
                                aria-haspopup="dialog"
                                on:click=move |_| sheet.show(&planned.exercise_id, Some(planned.clone()))
                            >
                                <span class="ex-link">{ex_name}</span>
                                {muscle}
                            </button>
                            <span class="ex-dose">
                                <span class="muted">{dose}</span>
                                <button
                                    class="small"
                                    aria-label=format!("Swap {ex_name}")
                                    on:click=move |_| {
                                        swapping.set(Some(id.clone()));
                                        swap_open.set(true);
                                    }
                                >
                                    "Swap"
                                </button>
                            </span>
                        </li>
                    }
                })
                .collect_view();
            let sets: u32 = s.exercises.iter().map(|pe| u32::from(pe.sets)).sum();
            view! {
                <section class="card session">
                    <div class="sess-head">
                        <div class="sess-title">
                            <h3>{s.name.clone()}</h3>
                            <span class="chip">
                                <Svg icon=Icon::Clock />
                                {format!("about {}", fmt_length(s))}
                            </span>
                            <p class="muted sess-meta">
                                {format!("{} exercises · {sets} sets", s.exercises.len())}
                            </p>
                        </div>
                        {share_map(&session_volume(s))}
                    </div>
                    <ul class="ex">{rows}</ul>
                </section>
            }
        })
        .collect_view();
    // Bars run from 0 to 20 sets, the most any target asks for, with a tick at the target.
    let scale = 20.0;
    let rows = Muscle::ALL
        .iter()
        .map(|&m| {
            let target = settings.target(m);
            let v = sets(&volume, m);
            let f = frequency.get(&m).copied().unwrap_or(0);
            let ok = v >= target && f >= 2;
            view! {
                <tr>
                    <td>
                        {m.name()}
                        {settings.focus.contains(&m).then(|| view! { <small class="muted">" focus"</small> })}
                    </td>
                    <td>
                        <span class="vcell">
                            <span class="v">{fmt_sets(v)}</span>
                            <span class="mini" aria-hidden="true">
                                <i class:met={v >= target} style:width=format!("{:.0}%", (v / scale * 100.0).min(100.0))></i>
                                <b style:left=format!("{:.0}%", target / scale * 100.0)></b>
                            </span>
                        </span>
                    </td>
                    <td>{format!("{f}x")}</td>
                    <td class:bad=!ok>
                        <span class="status">{if ok { "✓" } else { "!" }}</span>
                    </td>
                </tr>
            }
        })
        .collect_view();
    let legend = if settings.focus.is_empty() {
        format!(
            "Hard sets per muscle. The tick marks your target of {}.",
            fmt_sets(f32::from(settings.weekly_sets))
        )
    } else {
        "Hard sets per muscle. The tick marks each muscle's target.".to_string()
    };

    view! {
        {warnings}
        {sessions}
        <section class="card">
            <h3>"Weekly volume"</h3>
            <p class="muted">{legend}</p>
            <table class="vol">
                <thead>
                    <tr>
                        <th>"Muscle"</th>
                        <th>"Sets"</th>
                        <th>"Sessions"</th>
                        <th></th>
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
            <p class="muted">"A set counts fully for its main muscle and half for helper muscles."</p>
        </section>
    }
}

#[component]
fn Rules() -> impl IntoView {
    view! {
        <section class="card rules">
            <h3>"The rules behind your plan"</h3>
            <ul>
                <li>
                    "Every muscle at least twice a week. Two or more sessions a week built more strength; using it for every muscle is the app's choice. "
                    <a href="https://acsm.org/resistance-training-guidelines-update-2026/" target="_blank" rel="noopener">
                        "ACSM 2026"
                    </a>
                </li>
                <li>
                    "10–20 hard sets per muscle per week. More volume helps, but gains flatten past roughly 12–20 sets. "
                    <a href="https://sportrxiv.org/index.php/server/preprint/download/460/967/908" target="_blank" rel="noopener">
                        "Pelland et al."
                    </a>
                </li>
                <li>
                    "End sets 0–3 reps short of failure (RIR = reps in reserve). Failure isn't required. "
                    <a href="https://pmc.ncbi.nlm.nih.gov/articles/PMC9935748/" target="_blank" rel="noopener">
                        "Refalo 2023"
                    </a>
                </li>
                <li>
                    "Strength: heavy main lifts (3–6 reps, about 80%+ of your max) for 3 sets. "
                    <a href="https://acsm.org/resistance-training-guidelines-update-2026/" target="_blank" rel="noopener">
                        "ACSM 2026"
                    </a>
                </li>
                <li>
                    "Rest at least 90 s; longer showed no clear extra growth. "
                    <a href="https://www.frontiersin.org/articles/10.3389/fspor.2024.1429789/full" target="_blank" rel="noopener">
                        "Singer 2024"
                    </a>
                    " Heavy strength sets get 3 min. "
                    <a href="https://pubmed.ncbi.nlm.nih.gov/19204579/" target="_blank" rel="noopener">
                        "ACSM 2009"
                    </a>
                </li>
                <li>
                    "The last week of each block is a deload: half the sets, about 10% lighter, 2 more reps in reserve. In a survey, athletes deloaded about every 5–6 weeks; the exact cuts are the app's choice. "
                    <a href="https://doi.org/10.1186/s40798-024-00691-y" target="_blank" rel="noopener">
                        "Rogerson 2024"
                    </a>
                </li>
                <li>
                    "A rough day (two poor answers before a session) takes one set off each exercise and keeps the weights. That cut is the app's choice; too little sleep lowers strength in compound lifts. "
                    <a href="https://doi.org/10.1016/j.jsams.2018.01.012" target="_blank" rel="noopener">
                        "Knowles 2018"
                    </a>
                </li>
            </ul>
        </section>
    }
}
