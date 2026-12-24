//! Rest alerts: when a rest ends, the coach server (`worker/src/rest.js`)
//! sends this phone a push, so it alerts even when locked or in another app,
//! when the app itself can't beep. On Android a quiet notification also shows
//! the next set or the rest for the whole workout. Browser glue: `js/push.js`.

use crate::RestTimer;
use crate::coach::{self, Coach, endpoint};
use crate::icons::{Icon, Svg};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = gtPush, js_name = permission)]
    fn js_permission() -> Result<String, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtPush, js_name = android)]
    fn js_android() -> Result<bool, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtPush, js_name = enable)]
    fn js_enable(key: &str) -> Result<js_sys::Promise, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtPush, js_name = subscription)]
    fn js_subscription(key: &str) -> Result<js_sys::Promise, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtPush, js_name = disable)]
    fn js_disable() -> Result<js_sys::Promise, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtPush, js_name = panel)]
    fn js_panel(title: &str, body: &str) -> Result<js_sys::Promise, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtPush, js_name = clear)]
    fn js_clear() -> Result<js_sys::Promise, JsValue>;
}

/// On or off, kept on this phone only: another phone needs its own permission.
const SAVED: &str = "gym-trainer-rest-alerts";
/// With the app on screen this close to the end, the in-app beep will do.
const LEAD_MS: f64 = 3_000.0;

/// "default", "granted", "denied", or "unsupported" where the browser has
/// no push (an iPhone outside the Home Screen app).
fn permission() -> String {
    js_permission().unwrap_or_else(|_| "unsupported".into())
}

async fn wait(promise: Result<js_sys::Promise, JsValue>) -> Option<JsValue> {
    JsFuture::from(promise.ok()?).await.ok()
}

/// Runs a browser call whose result doesn't matter, without letting a
/// failure reach the console.
fn fire(promise: Result<js_sys::Promise, JsValue>) {
    spawn_local(async move {
        wait(promise).await;
    });
}

fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

/// What the coach server said about rest alerts.
#[derive(Clone, PartialEq)]
enum Setup {
    Checking,
    /// No access code, or the server didn't take it.
    NoCode,
    /// The server has no keys or timer, or is from before rest alerts.
    NotSetUp,
    Offline,
    /// The server's public key, which this phone subscribes with.
    Ready(String),
}

/// One request to the server's /rest.
enum Op {
    Set { end: f64, line: String },
    Cancel,
}

#[derive(Clone, Copy)]
pub struct RestAlerts {
    coach: Coach,
    setup: RwSignal<Setup>,
    permission: RwSignal<String>,
    /// None until the athlete chooses.
    on: RwSignal<Option<bool>>,
    /// Turning on failed after permission was given.
    failed: RwSignal<bool>,
    /// The next set as the Tag words it, for the alert and the panel.
    pub line: RwSignal<Option<String>>,
    /// The end of the rest an alert is set for on the server.
    set_for: StoredValue<Option<f64>>,
    /// Requests go one at a time, so a cancel never overtakes the alert it cancels.
    sending: StoredValue<bool>,
    queued: StoredValue<Option<Op>>,
    android: bool,
}

impl RestAlerts {
    pub fn new(coach: Coach) -> Self {
        let on = match storage()
            .and_then(|s| s.get_item(SAVED).ok().flatten())
            .as_deref()
        {
            Some("on") => Some(true),
            Some("off") => Some(false),
            _ => None,
        };
        Self {
            coach,
            setup: RwSignal::new(Setup::Checking),
            permission: RwSignal::new(permission()),
            on: RwSignal::new(on),
            failed: RwSignal::new(false),
            line: RwSignal::new(None),
            set_for: StoredValue::new(None),
            sending: StoredValue::new(false),
            queued: StoredValue::new(None),
            android: js_android().unwrap_or(false),
        }
    }

    /// Asks the server for its key: at start, and whenever the access code changes.
    fn check(self, code: Option<String>) {
        self.permission.set(permission());
        let (Some(url), Some(code)) = (endpoint("/rest"), code) else {
            self.setup.set(Setup::NoCode);
            return;
        };
        if self.permission.get_untracked() == "unsupported" {
            return;
        }
        self.setup.set(Setup::Checking);
        spawn_local(async move {
            let setup = match coach::send("GET", &url, &code, None, None).await {
                Err(_) => Setup::Offline,
                Ok(r) if r.status() == 401 => Setup::NoCode,
                Ok(r) if r.ok() => coach::response_text(&r)
                    .await
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .and_then(|v| v["key"].as_str().map(str::to_string))
                    .map_or(Setup::NotSetUp, Setup::Ready),
                Ok(_) => Setup::NotSetUp,
            };
            self.setup.set(setup);
        });
    }

    fn set_on(self, on: bool) {
        if let Some(s) = storage() {
            let _ = s.set_item(SAVED, if on { "on" } else { "off" });
        }
        self.on.set(Some(on));
    }

    /// From a tap, since iPhones only ask permission then. `then` runs once
    /// alerts are on.
    fn enable(self, then: impl FnOnce() + 'static) {
        let Setup::Ready(key) = self.setup.get_untracked() else {
            return;
        };
        self.failed.set(false);
        let asked = js_enable(&key);
        spawn_local(async move {
            let sub = wait(asked)
                .await
                .and_then(|v| v.as_string())
                .unwrap_or_default();
            self.permission.set(permission());
            if !sub.is_empty() {
                self.set_on(true);
                then();
            } else if self.permission.get_untracked() == "granted" {
                self.failed.set(true);
            }
        });
    }

    fn disable(self) {
        self.cancel();
        self.set_on(false);
        fire(js_disable());
    }

    /// A rest started or changed length: the alert moves to its new end.
    pub fn rest_set(self, end: f64, line: Option<String>) {
        if self.set_for.get_value() == Some(end) || self.on.get_untracked() != Some(true) {
            return;
        }
        // After the last set there is nothing to call you back for.
        let Some(line) = line else {
            self.cancel();
            return;
        };
        self.set_for.set_value(Some(end));
        self.send(Op::Set { end, line });
    }

    fn cancel(self) {
        let Some(end) = self.set_for.get_value() else {
            return;
        };
        self.set_for.set_value(None);
        // Past its end, the server has sent it already (the phone was locked).
        if js_sys::Date::now() < end {
            self.send(Op::Cancel);
        }
    }

    fn send(self, op: Op) {
        if self.sending.get_value() {
            // Only the latest matters: it replaces anything still waiting.
            self.queued.set_value(Some(op));
            return;
        }
        self.sending.set_value(true);
        spawn_local(async move {
            let mut next = Some(op);
            while let Some(op) = next {
                self.run(op).await;
                next = self.queued.try_update_value(Option::take).flatten();
            }
            self.sending.set_value(false);
        });
    }

    async fn run(self, op: Op) {
        let (Some(url), Some(code)) = (endpoint("/rest"), self.coach.code.get_untracked()) else {
            return;
        };
        let (end, line) = match op {
            Op::Cancel => {
                let _ = coach::send("DELETE", &url, &code, None, None).await;
                return;
            }
            Op::Set { end, line } => (end, line),
        };
        let key = match self.setup.get_untracked() {
            Setup::Ready(key) => key,
            _ => String::new(),
        };
        let sub = wait(js_subscription(&key))
            .await
            .and_then(|v| v.as_string())
            .unwrap_or_default();
        let Ok(sub) = serde_json::from_str::<serde_json::Value>(&sub) else {
            // The phone took the permission back: off until turned on again.
            self.permission.set(permission());
            if self.permission.get_untracked() != "granted" {
                self.set_on(false);
            }
            return;
        };
        let seconds = ((end - js_sys::Date::now()) / 1000.0).ceil();
        if seconds < 1.0 {
            return;
        }
        let body = serde_json::json!({
            "subscription": sub,
            "seconds": seconds as u32,
            "title": "Rest over",
            "body": line,
        });
        let _ = coach::send("PUT", &url, &code, Some(&body.to_string()), None).await;
    }

    /// The app-wide part: the server check, cancelling, and the Android panel.
    pub fn install(self, timer: RestTimer, active: Memo<bool>) {
        Effect::new(move |_| self.check(self.coach.code.get()));
        // Skipped or finished: cancel. Near the end with the app on screen,
        // the beep will do, so cancel too. Past the end, the server sent it.
        Effect::new(move |_| {
            let Some(end) = timer.end_ms.get() else {
                self.cancel();
                return;
            };
            let now = timer.now_ms.get();
            if self.set_for.get_value() != Some(end) {
                return;
            }
            if now >= end {
                self.set_for.set_value(None);
            } else if end - now <= LEAD_MS && !document().hidden() {
                self.cancel();
            }
        });
        Effect::new(move |_| {
            if !active.get() {
                self.line.set(None);
            }
        });
        // Android: the next set, or the rest and its end time.
        let panel = Memo::new(move |_| {
            if !self.android || self.on.get() != Some(true) || !active.get() {
                return None;
            }
            let line = self.line.get();
            let resting = timer.end_ms.get().filter(|end| *end > timer.now_ms.get());
            Some(match (resting, line) {
                (Some(end), line) => (
                    format!("Rest until {}", clock(end)),
                    line.unwrap_or_else(|| "Last set done".into()),
                ),
                (None, Some(line)) => ("Up next".to_string(), line),
                (None, None) => (
                    "All sets logged".to_string(),
                    "Open Next Set to finish.".to_string(),
                ),
            })
        });
        Effect::new(move |shown: Option<bool>| match panel.get() {
            Some((title, body)) => {
                fire(js_panel(&title, &body));
                true
            }
            None => {
                if shown == Some(true) {
                    fire(js_clear());
                }
                false
            }
        });
        // Back in the app: the panel comes back if it was swiped away, and
        // an iPhone's rest alert, now out of date, goes.
        window_event_listener(leptos::ev::visibilitychange, move |_| {
            if document().hidden() {
                return;
            }
            self.permission.set(permission());
            match panel.get_untracked() {
                Some((title, body)) => fire(js_panel(&title, &body)),
                None => fire(js_clear()),
            }
        });
    }
}

/// "14:32".
fn clock(ms: f64) -> String {
    let d = js_sys::Date::new(&JsValue::from_f64(ms));
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}

/// What the Settings card shows.
#[derive(Clone, PartialEq)]
enum Shows {
    NoServer,
    Unsupported,
    Blocked,
    NoCode,
    Checking,
    NotSetUp,
    Offline,
    Off,
    On,
}

impl RestAlerts {
    fn shows(self) -> Shows {
        if !coach::configured() {
            return Shows::NoServer;
        }
        let permission = self.permission.get();
        match permission.as_str() {
            "unsupported" => return Shows::Unsupported,
            "denied" => return Shows::Blocked,
            "granted" if self.on.get() == Some(true) => return Shows::On,
            _ => {}
        }
        match self.setup.get() {
            Setup::Checking => Shows::Checking,
            Setup::NoCode => Shows::NoCode,
            Setup::NotSetUp => Shows::NotSetUp,
            Setup::Offline => Shows::Offline,
            Setup::Ready(_) => Shows::Off,
        }
    }
}

/// The Rest alerts card in Settings.
#[component]
pub fn RestAlertsCard() -> impl IntoView {
    let alerts = expect_context::<RestAlerts>();
    let shows = Memo::new(move |_| alerts.shows());
    let note = move || match shows.get() {
        Shows::NoServer => "Rest alerts need the coach server, which isn't set up in this build.",
        Shows::Unsupported => {
            "This browser can't show alerts. On an iPhone, add Next Set to your Home Screen and open it from there."
        }
        Shows::Blocked => {
            "Notifications are off for Next Set. Turn them on in your phone's Settings, then come back here."
        }
        Shows::NoCode => {
            "Rest alerts go through your coach server, so they need your access code. Enter it in the Coach tab."
        }
        Shows::Checking => "Checking your coach server…",
        Shows::NotSetUp => "Your coach server isn't set up for rest alerts yet.",
        Shows::Offline => "Couldn't reach your coach server. Try again when you're online.",
        Shows::Off if alerts.failed.get() => "This phone couldn't set up alerts. Try again.",
        Shows::Off => "",
        Shows::On => "On for this phone.",
    };
    view! {
        <section class="card rest-alerts">
            <h2 class="card-title">
                <Svg icon=Icon::Bell />
                "Rest alerts"
            </h2>
            <p>
                "When a rest ends, your phone alerts you with the next set, even when it's locked or you're in another app."
                {alerts
                    .android
                    .then_some(" A quiet notification also shows your next set or rest for the whole workout.")}
            </p>
            <p
                class="rest-status"
                class:on=move || shows.get() == Shows::On
                class:bad=move || matches!(shows.get(), Shows::Blocked | Shows::Offline)
                role="status"
            >
                {note}
            </p>
            <Show when=move || shows.get() == Shows::Off>
                <div class="row">
                    <button class="primary" on:click=move |_| alerts.enable(|| ())>
                        "Turn on"
                    </button>
                </div>
            </Show>
            <Show when=move || shows.get() == Shows::On>
                <div class="row">
                    <button on:click=move |_| alerts.disable()>"Turn off"</button>
                </div>
            </Show>
            <Show when=move || shows.get() == Shows::Offline>
                <div class="row">
                    <button on:click=move |_| alerts.check(alerts.coach.code.get_untracked())>
                        "Try again"
                    </button>
                </div>
            </Show>
            <p class="muted fine">
                "Alerts need signal at the gym. Without it you still get the beep in the app."
            </p>
        </section>
    }
}

/// Asked once, at the top of a workout, until the athlete chooses.
#[component]
pub fn RestAlertsAsk() -> impl IntoView {
    let alerts = expect_context::<RestAlerts>();
    let timer = expect_context::<RestTimer>();
    let ask = move || {
        alerts.on.get().is_none()
            && alerts.permission.get() == "default"
            && matches!(alerts.setup.get(), Setup::Ready(_))
    };
    // Turned on during a rest: that rest gets its alert too.
    let turn_on = move |_| {
        alerts.enable(move || {
            if let Some(end) = timer.end_ms.get_untracked() {
                alerts.rest_set(end, alerts.line.get_untracked());
            }
        });
    };
    view! {
        <Show when=ask>
            <section class="card rest-ask">
                <p>"Get an alert on your lock screen when a rest ends?"</p>
                <div class="row">
                    <button class="primary" on:click=turn_on>
                        "Turn on"
                    </button>
                    <button on:click=move |_| alerts.set_on(false)>"Not now"</button>
                </div>
            </section>
        </Show>
    }
}
