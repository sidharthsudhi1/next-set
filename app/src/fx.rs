//! Motion, ported from Magic UI (magicui.design). Magic UI ships React +
//! Tailwind + motion components, so these are rewrites in Leptos and plain CSS:
//!
//! - `Ring`: Animated Circular Progress Bar (rest timer).
//! - `Ticker`: Number Ticker (workout summary and progress stats).
//! - `Confetti`: Confetti (finishing a workout). CSS particles, no canvas library.
//! - Blur Fade and Shimmer Button are CSS only: `.fade-in` and `button.shimmer`
//!   in style.css.
//!
//! Everything stands still when the phone asks for reduced motion.
//!
//! Sheet motion runs on anime.js through `js/motion.js` (`window.gtMotion`).
//! If that script is missing, the calls fail quietly and nothing animates.

use leptos::prelude::*;
use std::cell::Cell;
use std::f64::consts::PI;
use std::rc::Rc;
use std::time::Duration;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = gtMotion, js_name = sheetIn)]
    fn js_sheet_in(el: &web_sys::Element) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtMotion, js_name = sheetOut)]
    fn js_sheet_out(el: &web_sys::Element, done: &js_sys::Function) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtMotion, js_name = roll)]
    fn js_roll(el: &web_sys::Element) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtAlerts, js_name = unlock)]
    fn js_unlock_sound() -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtAlerts, js_name = beep)]
    fn js_beep() -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtAlerts, js_name = keepAwake)]
    fn js_keep_awake(on: bool) -> Result<(), JsValue>;
}

/// Rolls a changed number up into place.
pub fn roll(el: &web_sys::Element) {
    let _ = js_roll(el);
}

/// Lets the rest beep play later. Call from a tap: iOS only starts audio then.
pub fn unlock_sound() {
    let _ = js_unlock_sound();
}

pub fn beep() {
    let _ = js_beep();
}

/// Keeps the screen on (or lets it sleep again).
pub fn keep_awake(on: bool) {
    let _ = js_keep_awake(on);
}

/// Slides a bottom sheet's panel up into view.
pub fn sheet_in(el: &web_sys::Element) {
    let _ = js_sheet_in(el);
}

/// Slides the panel down, then runs `done`. Runs `done` at once if motion.js
/// is unavailable, so the sheet always closes.
pub fn sheet_out(el: &web_sys::Element, done: impl FnOnce() + 'static) {
    let slot = Rc::new(Cell::new(Some(done)));
    let from_js = slot.clone();
    let callback = Closure::once_into_js(move || {
        if let Some(f) = from_js.take() {
            f();
        }
    });
    if js_sheet_out(el, callback.unchecked_ref()).is_err()
        && let Some(f) = slot.take()
    {
        f();
    }
}

/// Whether the phone asks for less motion (an accessibility setting).
pub fn reduced_motion() -> bool {
    window()
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

/// "set" for one, else "sets".
pub fn set_word(n: usize) -> &'static str {
    if n == 1 { "set" } else { "sets" }
}

/// "12,340".
pub fn fmt_int(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

const RADIUS: f64 = 45.0;
const CIRCUMFERENCE: f64 = 2.0 * PI * RADIUS;
/// Gap between the two arcs, in percent of the circle (Magic UI's `--gap-percent`).
const GAP: f64 = 5.0;

/// Two arcs on one circle: the accent arc is `fraction` of the way round from
/// the top, the faint arc fills the rest, with a small gap at both ends.
#[component]
pub fn Ring(#[prop(into)] fraction: Signal<f64>) -> impl IntoView {
    let percent = move || fraction.get().clamp(0.0, 1.0) * 100.0;
    let arc = |percent: f64| format!("{:.2} {CIRCUMFERENCE:.2}", percent * CIRCUMFERENCE / 100.0);
    let rest = move || (100.0 - percent() - 2.0 * GAP).max(0.0);
    view! {
        <svg class="ring" viewBox="0 0 100 100" aria-hidden="true" focusable="false">
            <circle
                class="ring-track"
                cx="50"
                cy="50"
                r="45"
                transform="rotate(-90 50 50)"
                style:stroke-dasharray=move || arc(rest())
                style:stroke-dashoffset=move || format!("{:.2}", -(percent() + GAP) * CIRCUMFERENCE / 100.0)
                style:opacity=move || if rest() < 1.0 { "0" } else { "1" }
            />
            <circle
                class="ring-fill"
                cx="50"
                cy="50"
                r="45"
                transform="rotate(-90 50 50)"
                style:stroke-dasharray=move || arc(percent())
                style:opacity=move || if percent() < 0.5 { "0" } else { "1" }
            />
        </svg>
    }
}

/// Counts up from zero to `value` with an ease-out, then shows the exact value.
#[component]
pub fn Ticker(value: i64) -> impl IntoView {
    let animate = value > 0 && !reduced_motion();
    let shown = RwSignal::new(if animate { 0 } else { value });
    if animate {
        let start = js_sys::Date::now();
        let handle = StoredValue::new(None::<IntervalHandle>);
        let stop = move || {
            if let Some(h) = handle.try_get_value().flatten() {
                h.clear();
            }
        };
        let tick = move || {
            let t = ((js_sys::Date::now() - start) / 900.0).min(1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            shown.set((value as f64 * eased).round() as i64);
            if t >= 1.0 {
                stop();
            }
        };
        handle.set_value(set_interval_with_handle(tick, Duration::from_millis(16)).ok());
        on_cleanup(stop);
    }
    view! { <span class="ticker">{move || fmt_int(shown.get())}</span> }
}

/// Paper bits in the world's own colours: Hevy blue and Tag white.
const CONFETTI_COLORS: [&str; 4] = ["#1d83ea", "#f4f4f0", "#4da3f5", "#1670d0"];

/// A one-off burst of paper bits over the whole screen. Hidden from screen
/// readers and taps; skipped entirely when the phone asks for reduced motion.
#[component]
pub fn Confetti() -> impl IntoView {
    if reduced_motion() {
        return ().into_any();
    }
    let random = js_sys::Math::random;
    let pieces = (0..48)
        .map(|i| {
            let angle = random() * PI;
            let speed = 140.0 + random() * 200.0;
            let style = format!(
                "--x:{:.0}px;--y:{:.0}px;--f:{:.0}px;--r:{:.0}deg;--d:{:.0}ms;--w:{:.0}px;--h:{:.0}px;--c:{}",
                angle.cos() * speed,
                -angle.sin() * speed,
                160.0 + random() * 220.0,
                (random() - 0.5) * 1080.0,
                random() * 150.0,
                6.0 + random() * 5.0,
                8.0 + random() * 8.0,
                CONFETTI_COLORS[i % CONFETTI_COLORS.len()],
            );
            view! { <i style=style></i> }
        })
        .collect_view();
    view! { <div class="confetti" aria-hidden="true">{pieces}</div> }.into_any()
}
