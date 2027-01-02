//! Zero-One: an offline-first PWA. The UI lives here; every training
//! rule lives in the `engine` crate.

mod body_map;
mod coach;
mod coach_tab;
mod data_tab;
mod exercise_sheet;
mod fx;
mod height;
mod icons;
mod install;
mod plan_tab;
mod progress_tab;
mod rest_alert;
mod sheet;
mod storage;
mod sync;
mod units;
mod workout_tab;

use engine::data::AppData;
use icons::{Icon, Svg};
use leptos::prelude::*;
use std::time::Duration;
use wasm_bindgen::JsValue;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// New screens start at the top, not wherever the last one was scrolled to.
pub fn scroll_to_top() {
    window().scroll_to_with_x_and_y(0.0, 0.0);
}

pub fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

/// "2 Dec 2026" in the phone's local time.
pub fn fmt_date(ms: i64) -> String {
    let d = js_sys::Date::new(&JsValue::from_f64(ms as f64));
    format!(
        "{} {} {}",
        d.get_date(),
        MONTHS[d.get_month() as usize],
        d.get_full_year()
    )
}

/// "today at 14:05", or the date for an earlier day.
pub fn fmt_when(ms: i64) -> String {
    let d = js_sys::Date::new(&JsValue::from_f64(ms as f64));
    let now = js_sys::Date::new_0();
    if d.to_date_string() == now.to_date_string() {
        format!("today at {:02}:{:02}", d.get_hours(), d.get_minutes())
    } else {
        fmt_date(ms)
    }
}

/// Monday-to-Sunday week number in the phone's local time. Only differences
/// between two of these mean anything.
pub fn local_week(ms: i64) -> i64 {
    let offset_min = js_sys::Date::new(&JsValue::from_f64(ms as f64)).get_timezone_offset();
    let local_day = (ms - (offset_min * 60_000.0) as i64).div_euclid(DAY_MS);
    // 1 Jan 1970 was a Thursday, so shift by 3 days to start weeks on Monday.
    (local_day + 3).div_euclid(7)
}

/// This local week: its number and the moment Monday began.
pub fn this_week() -> engine::data::Week {
    let number = local_week(now_ms());
    // Monday's date as if it were UTC, then shifted to local midnight.
    let monday = (number * 7 - 3) * DAY_MS;
    let offset_min = js_sys::Date::new(&JsValue::from_f64(monday as f64)).get_timezone_offset();
    engine::data::Week {
        number,
        start_ms: monday + (offset_min * 60_000.0) as i64,
    }
}

/// Countdown between sets, shared by the workout's Tag and the bar above the tabs.
#[derive(Clone, Copy)]
pub struct RestTimer {
    end_ms: RwSignal<Option<f64>>,
    /// Length of the current rest, for the ring.
    total_ms: RwSignal<f64>,
    now_ms: RwSignal<f64>,
    buzzed: RwSignal<bool>,
}

/// How long "GO" stays up after a rest before the Tag shows the next set.
const GO_MS: f64 = 3_000.0;

impl RestTimer {
    pub fn start(&self, seconds: u16) {
        let now = js_sys::Date::now();
        self.now_ms.set(now);
        self.buzzed.set(false);
        self.total_ms.set(f64::from(seconds) * 1000.0);
        self.end_ms.set(Some(now + f64::from(seconds) * 1000.0));
    }

    pub fn stop(&self) {
        self.end_ms.set(None);
    }

    /// Lengthens or shortens the rest that is running.
    pub fn adjust(&self, seconds: i32) {
        let now = js_sys::Date::now();
        let Some(end) = self.end_ms.get_untracked().filter(|end| *end > now) else {
            return;
        };
        let delta = f64::from(seconds) * 1000.0;
        let new_end = (end + delta).max(now);
        self.total_ms.update(|t| *t = (*t + delta).max(1.0));
        self.now_ms.set(now);
        self.end_ms.set(Some(new_end));
    }

    /// Milliseconds of rest left (negative once it is over), while a rest runs.
    pub fn left_ms(&self) -> Option<f64> {
        self.end_ms.get().map(|end| end - self.now_ms.get())
    }

    /// Share of the rest still to go, for the ring.
    pub fn fraction(&self) -> f64 {
        self.left_ms()
            .map_or(0.0, |ms| (ms / self.total_ms.get().max(1.0)).max(0.0))
    }
}

/// "52 min + 8 min warm-up": the session length setting covers the lifting,
/// and the timer runs from Start, warm-up included.
pub fn fmt_length(session: &engine::program::Session) -> String {
    format!(
        "{} min + {} min warm-up",
        session.minutes(),
        session.warm_up_minutes()
    )
}

/// "1:05".
pub fn fmt_clock(seconds: i64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Whether the workout in progress fills the screen (true) or waits behind
/// the bar above the tabs (false).
#[derive(Clone, Copy)]
pub struct WorkoutOpen(pub RwSignal<bool>);

/// Whether the browser agreed to keep this site's data (None until it answers).
#[derive(Clone, Copy)]
pub struct Persisted(pub RwSignal<Option<bool>>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Today,
    Program,
    Progress,
    Coach,
}

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}

#[component]
fn App() -> impl IntoView {
    let state = RwSignal::new(storage::load());
    // A plan made before training blocks existed starts its first block now.
    state.update_untracked(|d| {
        if let Some(plan) = d.plan.as_mut()
            && plan.start_week == 0
        {
            plan.start_week = local_week(now_ms());
        }
    });
    provide_context(state);
    let sync = sync::Sync::new(state.with_untracked(|d| d.changed_last_key()));
    provide_context(sync);
    // Save after every change, including each logged set. A change to settings,
    // plan, rotation or the workout in progress is stamped with the time, so
    // merging with the cloud copy knows which side changed last.
    Effect::new(move |_| {
        let key = state.with(|d| d.changed_last_key());
        if sync.known_key.with_value(|k| *k != key) {
            sync.known_key.set_value(key);
            state.update_untracked(|d| d.updated_ms = now_ms());
        }
        state.with(storage::save);
    });
    // Another open copy of the app (say a browser tab next to the installed app)
    // saved newer data. Take it, so this copy can't overwrite it with stale state.
    window_event_listener(leptos::ev::storage, move |ev| {
        if ev.key().as_deref() == Some(storage::KEY) {
            let fresh = storage::load();
            sync.known_key.set_value(fresh.changed_last_key());
            state.set(fresh);
        }
    });

    let persisted = Persisted(RwSignal::new(None));
    provide_context(persisted);
    storage::request_persistence(persisted.0);

    let timer = RestTimer {
        end_ms: RwSignal::new(None),
        total_ms: RwSignal::new(1.0),
        now_ms: RwSignal::new(js_sys::Date::now()),
        buzzed: RwSignal::new(false),
    };
    provide_context(timer);
    // Tick four times a second, only while a rest is running.
    Effect::new(move |prev: Option<Option<IntervalHandle>>| {
        if let Some(Some(handle)) = prev {
            handle.clear();
        }
        timer.end_ms.get().and_then(|_| {
            set_interval_with_handle(
                move || timer.now_ms.set(js_sys::Date::now()),
                Duration::from_millis(250),
            )
            .ok()
        })
    });
    // Beep and buzz once when the rest is over, show GO for a moment, then
    // stop. iPhones have no vibration API, and calling a missing JS function
    // would throw straight through the app, so check first.
    Effect::new(move |_| {
        let Some(end) = timer.end_ms.get() else {
            return;
        };
        let now = timer.now_ms.get();
        if now >= end && !timer.buzzed.get_untracked() {
            timer.buzzed.set(true);
            fx::beep();
            let navigator = window().navigator();
            if js_sys::Reflect::has(&navigator, &JsValue::from_str("vibrate")).unwrap_or(false) {
                let _ = navigator.vibrate_with_duration(400);
            }
        }
        if now >= end + GO_MS {
            timer.stop();
        }
    });

    let first_tab = state.with_untracked(|d| {
        if d.plan.is_none() {
            Tab::Program
        } else {
            Tab::Today
        }
    });
    let tab = RwSignal::new(first_tab);
    provide_context(tab);
    provide_context(RwSignal::new(None::<workout_tab::Summary>));
    // Any exercise, wherever it is named, opens the one exercise sheet.
    provide_context(exercise_sheet::ExerciseSheet::new());
    provide_context(progress_tab::LiftLink(RwSignal::new(None)));
    // A workout in progress fills the screen, also after a reload.
    let active = Memo::new(move |_| state.with(|d| d.active.is_some()));
    let open = WorkoutOpen(RwSignal::new(active.get_untracked()));
    provide_context(open);
    Effect::new(move |_| {
        if !active.get() {
            open.0.set(false);
        }
    });
    // The screen stays on for the whole workout, so the rest beep is heard.
    Effect::new(move |_| fx::keep_awake(active.get()));
    let coach = coach::Coach::new();
    provide_context(coach);
    let alerts = rest_alert::RestAlerts::new(coach);
    provide_context(alerts);
    alerts.install(timer, active);
    let coach_view = coach_tab::CoachView {
        chat: RwSignal::new(false),
        dot: RwSignal::new(false),
    };
    provide_context(coach_view);
    // An answer or error that arrives while another tab shows puts a dot on
    // the Coach tab until it is opened.
    Effect::new(move |was_busy: Option<bool>| {
        let busy = coach.busy.get();
        if was_busy == Some(true) && !busy && tab.get_untracked() != Tab::Coach {
            coach_view.dot.set(true);
        }
        busy
    });
    // Cloud backup: pull and merge at start and whenever a code is saved, back
    // up shortly after changes, and right away when the app goes to the background.
    Effect::new(move |_| {
        if coach.code.get().is_some() {
            sync.run(state, coach);
        }
    });
    Effect::new(move |prev: Option<()>| {
        state.track();
        if prev.is_some() {
            sync.schedule(state, coach);
        }
    });
    window_event_listener(leptos::ev::visibilitychange, move |_| {
        if document().hidden() {
            sync.flush(state, coach);
        }
    });
    let tabs = [
        (Tab::Today, "Today", Icon::Dumbbell),
        (Tab::Program, "Program", Icon::Calendar),
        (Tab::Progress, "Progress", Icon::Chart),
        (Tab::Coach, "Coach", Icon::Message),
    ];
    let settings = RwSignal::new(false);
    let guide = state.with_untracked(install::Guide::new);
    provide_context(guide);
    let units = units::units(state);

    let shell = move || {
        if guide.0.get().is_some() {
            return view! { <install::InstallGuide /> }.into_any();
        }
        view! {
        <header class="top">
            <h1 class="wordmark">"Zero-One"</h1>
            <button
                class="icon-btn"
                aria-label="Settings"
                aria-haspopup="dialog"
                on:click=move |_| settings.set(true)
            >
                <Svg icon=Icon::Settings />
            </button>
        </header>
        <main>
            {move || {
                let tab = tab.get();
                // A switch of units builds Today again. The other screens
                // follow it themselves, so nothing typed there is lost.
                if tab == Tab::Today {
                    units.get();
                }
                match tab {
                    Tab::Today => view! { <workout_tab::WorkoutTab /> }.into_any(),
                    Tab::Program => view! { <plan_tab::PlanTab /> }.into_any(),
                    Tab::Progress => view! { <progress_tab::ProgressTab /> }.into_any(),
                    Tab::Coach => view! { <coach_tab::CoachTab /> }.into_any(),
                }
            }}
        </main>
        <sheet::Sheet open=settings title="Settings">
            <data_tab::DataTab />
        </sheet::Sheet>
        <Show when=move || active.get()>
            <WorkoutBar />
        </Show>
        <nav
            class="tabs"
            aria-label="Sections"
            style=move || format!("--tab:{}", tabs.iter().position(|(t, ..)| *t == tab.get()).unwrap_or(0))
        >
            {tabs
                .into_iter()
                .map(|(t, label, icon)| {
                    view! {
                        <button
                            class:active=move || tab.get() == t
                            aria-current=move || (tab.get() == t).then_some("page")
                            on:click=move |_| {
                                // The Coach tab opens on the desk, also when
                                // tapped while it shows the chat.
                                if t == Tab::Coach {
                                    coach_view.chat.set(false);
                                    coach_view.dot.set(false);
                                }
                                if tab.get_untracked() != t {
                                    tab.set(t);
                                    scroll_to_top();
                                } else if t == Tab::Coach {
                                    scroll_to_top();
                                }
                            }
                        >
                            <span class="tab-ico">
                                <Svg icon />
                                <Show when=move || t == Tab::Coach && coach_view.dot.get()>
                                    <span class="dot" aria-hidden="true"></span>
                                </Show>
                            </span>
                            <span class="tab-label">{label}</span>
                            <Show when=move || t == Tab::Coach && coach_view.dot.get()>
                                <span class="sr-only">" new answer"</span>
                            </Show>
                        </button>
                    }
                })
                .collect_view()}
        </nav>
        }
        .into_any()
    };
    view! {
        <Show when=move || active.get() && open.0.get() fallback=shell>
            // Built again if the unit changes under it, from another copy of
            // the app or the cloud.
            {move || {
                units.get();
                view! { <workout_tab::ActiveWorkout /> }
            }}
        </Show>
        <exercise_sheet::ExerciseInfo />
    }
}

/// Above the tabs while a workout waits in the background: the rest left, or
/// the session, and a tap to go back to it.
#[component]
fn WorkoutBar() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let timer = expect_context::<RestTimer>();
    let open = expect_context::<WorkoutOpen>();
    let name = move || {
        state.with(|d| {
            d.active
                .as_ref()
                .map(|w| w.session_name.clone())
                .unwrap_or_default()
        })
    };
    let fraction = Signal::derive(move || timer.fraction());
    let status = move || match timer.left_ms() {
        Some(ms) if ms > 0.0 => format!("Rest {}", fmt_clock((ms / 1000.0).ceil() as i64)),
        Some(_) => "Rest over. Next set!".to_string(),
        None => "Workout in progress".to_string(),
    };
    view! {
        <button
            class="wk-mini"
            class:over=move || timer.left_ms().is_some_and(|ms| ms <= 0.0)
            on:click=move |_| {
                open.0.set(true);
                scroll_to_top();
            }
        >
            <Show when=move || timer.left_ms().is_some()>
                <fx::Ring fraction />
            </Show>
            <span class="wk-mini-text">
                // Condensed numerals for the countdown only; sentences stay in the UI face.
                <strong class:num=move || timer.left_ms().is_some_and(|ms| ms > 0.0)>{status}</strong>
                <span>{name}</span>
            </span>
            <span class="wk-mini-go">"Resume"</span>
        </button>
    }
}
