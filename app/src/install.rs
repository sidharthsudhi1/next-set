//! "Add to home screen": the first thing a phone visitor sees, and a card in
//! Settings. An iPhone keeps Safari's data and the home screen app's apart,
//! so this comes before there is a plan that would be left behind.

use crate::icons::{Icon, Svg};
use crate::{scroll_to_top, storage};
use engine::data::AppData;
use leptos::{html::H1, prelude::*};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = gtInstall, js_name = kind)]
    fn js_kind() -> Result<String, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtInstall, js_name = state)]
    fn js_state() -> Result<String, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtInstall, js_name = link)]
    fn js_link() -> Result<String, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtInstall, js_name = prompt)]
    fn js_prompt() -> Result<js_sys::Promise, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtInstall, js_name = copy)]
    fn js_copy() -> Result<js_sys::Promise, JsValue>;
}

/// The browsers whose steps differ. See `kind` in install.js.
#[derive(Clone, Copy, PartialEq)]
enum Browser {
    Safari,
    Safari26,
    IosChrome,
    IosOther,
    IosInApp,
    Android,
    Samsung,
    Firefox,
    AndroidInApp,
}

impl Browser {
    /// None on a computer and in the installed app: nothing to add there.
    fn here() -> Option<Self> {
        Some(match js_kind().ok()?.as_str() {
            "ios-safari" => Self::Safari,
            "ios-safari-26" => Self::Safari26,
            "ios-chrome" => Self::IosChrome,
            "ios-other" => Self::IosOther,
            "ios-in-app" => Self::IosInApp,
            "android" => Self::Android,
            "android-samsung" => Self::Samsung,
            "android-firefox" => Self::Firefox,
            "android-in-app" => Self::AndroidInApp,
            _ => return None,
        })
    }

    fn in_app(self) -> bool {
        matches!(self, Self::IosInApp | Self::AndroidInApp)
    }

    /// The home screen app starts with none of this browser's data.
    fn starts_empty(self) -> bool {
        matches!(
            self,
            Self::Safari | Self::Safari26 | Self::IosChrome | Self::IosOther | Self::IosInApp
        )
    }
}

/// Where the guide was opened from, which decides how it ends.
#[derive(Clone, Copy, PartialEq)]
pub enum From {
    FirstVisit,
    Settings,
}

/// The guide, while it fills the screen.
#[derive(Clone, Copy)]
pub struct Guide(pub RwSignal<Option<From>>);

impl Guide {
    /// Open on a phone's first visit: nothing saved yet, and not skipped before.
    pub fn new(data: &AppData) -> Self {
        let fresh = data.plan.is_none() && data.logs.is_empty() && data.active.is_none();
        let show = fresh && !storage::guide_seen() && Browser::here().is_some();
        Self(RwSignal::new(show.then_some(From::FirstVisit)))
    }
}

/// What to look for on the phone's own screen.
#[derive(Clone, Copy)]
enum Look {
    Icon(Icon),
    /// The app's icon, as it will sit on the home screen.
    App,
}

type Step = (&'static str, &'static str, Look);

const EXPORT: Step = (
    "Export a backup",
    "The app starts empty, so take your plan and workouts with you.",
    Look::Icon(Icon::Download),
);
const IMPORT: Step = (
    "Import the backup",
    "In the app, open Settings and tap Import backup.",
    Look::Icon(Icon::Upload),
);

fn steps(browser: Browser) -> Vec<Step> {
    let share = |hint| ("Tap Share", hint, Look::Icon(Icon::Share));
    let add_to = (
        "Tap Add to Home Screen",
        "Not in the list? Scroll down, or tap View More.",
        Look::Icon(Icon::AddSquare),
    );
    let add = (
        "Tap Add",
        "Then open Next Set from your home screen.",
        Look::App,
    );
    let open = (
        "Open Next Set",
        "It's on your home screen or in your app list.",
        Look::App,
    );
    let copy = (
        "Copy the link",
        "This app's built-in browser can't add Next Set.",
        Look::Icon(Icon::Link),
    );
    let paste = (
        "Paste the link",
        "It goes in the address bar. The next steps show there.",
        Look::App,
    );
    match browser {
        Browser::Safari => vec![share("It's in Safari's toolbar."), add_to, add],
        Browser::Safari26 => vec![
            (
                "Tap the ••• button",
                "It's beside the address. If you see Share instead, skip this.",
                Look::Icon(Icon::More),
            ),
            share("It's in the menu that opens."),
            add_to,
            add,
        ],
        Browser::IosChrome => vec![share("It's beside the address."), add_to, add],
        Browser::IosOther => vec![
            (
                "Open the browser menu",
                "If you see Share already, skip this.",
                Look::Icon(Icon::Menu),
            ),
            share("It's in the menu that opens."),
            add_to,
            add,
        ],
        Browser::Android => vec![
            (
                "Tap the ⋮ menu",
                "It's beside the address.",
                Look::Icon(Icon::MoreVertical),
            ),
            (
                "Tap Add to home screen",
                "It may say Install app. Then tap Install.",
                Look::Icon(Icon::AddSquare),
            ),
            open,
        ],
        Browser::Samsung => vec![
            (
                "Tap the ☰ menu",
                "It's in the browser's toolbar.",
                Look::Icon(Icon::Menu),
            ),
            (
                "Tap Add page to",
                "Then choose Home screen.",
                Look::Icon(Icon::AddSquare),
            ),
            open,
        ],
        Browser::Firefox => vec![
            (
                "Tap the ⋮ menu",
                "It's beside the address.",
                Look::Icon(Icon::MoreVertical),
            ),
            (
                "Tap Add app to Home screen",
                "It may say Install.",
                Look::Icon(Icon::AddSquare),
            ),
            open,
        ],
        Browser::IosInApp => vec![
            copy,
            (
                "Open Safari",
                "Leave this app and open Safari.",
                Look::Icon(Icon::Compass),
            ),
            paste,
        ],
        Browser::AndroidInApp => vec![
            copy,
            (
                "Open Chrome",
                "Leave this app and open Chrome.",
                Look::Icon(Icon::Compass),
            ),
            paste,
        ],
    }
}

#[component]
pub fn InstallGuide() -> impl IntoView {
    let Guide(guide) = expect_context::<Guide>();
    let state = expect_context::<RwSignal<AppData>>();
    let browser = Browser::here();
    let from = guide.get_untracked().unwrap_or(From::FirstVisit);
    let first = from == From::FirstVisit;
    let in_app = browser.is_some_and(Browser::in_app);
    // Nothing to carry over on a first visit, and the link comes first in-app.
    let carry = !first && !in_app && browser.is_some_and(Browser::starts_empty);

    let chrome = RwSignal::new(js_state().unwrap_or_default());
    let on_change = window_event_listener_untyped("gt-install", move |_| {
        chrome.set(js_state().unwrap_or_default());
    });
    on_cleanup(move || on_change.remove());
    let installed = Memo::new(move |_| chrome.with(|s| s == "installed"));
    Effect::new(move |_| {
        if installed.get() {
            storage::set_guide_seen();
        }
    });

    // The screen changed, so start at its top and read its title out first.
    let heading = NodeRef::<H1>::new();
    Effect::new(move |_| {
        if let Some(h) = heading.get() {
            scroll_to_top();
            let _ = h.focus();
        }
    });

    let message = RwSignal::new(String::new());
    let copy = move |_| {
        leptos::task::spawn_local(async move {
            let copied = match js_copy() {
                Ok(promise) => JsFuture::from(promise).await.is_ok_and(|v| v.is_truthy()),
                Err(_) => false,
            };
            message.set(if copied {
                "Link copied.".into()
            } else {
                "Couldn't copy. Press and hold the link above to copy it.".into()
            });
        });
    };
    let leave = move |_| {
        storage::set_guide_seen();
        guide.set(None);
        scroll_to_top();
    };

    let mut steps = browser.map(steps).unwrap_or_default();
    if carry {
        steps.insert(0, EXPORT);
        steps.push(IMPORT);
    }
    let steps = StoredValue::new(steps);
    let list = move || {
        steps
        .get_value()
        .into_iter()
        .map(|(title, hint, look)| {
            view! {
                <li>
                    <div>
                        <strong>{title}</strong>
                        <p>{hint}</p>
                    </div>
                    {match look {
                        Look::Icon(icon) => view! { <span class="look"><Svg icon /></span> }.into_any(),
                        Look::App => {
                            view! { <img class="look" src="icons/apple-touch-icon.png" alt="" /> }.into_any()
                        }
                    }}
                </li>
            }
        })
        .collect_view()
    };

    view! {
        <main class="install">
            <h1 node_ref=heading tabindex="-1">
                {move || match (installed.get(), in_app) {
                    (true, _) => "Next Set is installed",
                    (_, true) => "Open Next Set in your browser",
                    _ => "Add Next Set to your home screen",
                }}
            </h1>
            <p class="lead">
                {move || match (installed.get(), in_app) {
                    (true, _) => "Open it from your home screen or app list. It can take a moment to appear.",
                    (_, true) => "From there you can add it to your home screen, like any other app.",
                    _ if chrome.with(|s| s == "ready") => "Tap Install app below. If that doesn't work, follow these steps.",
                    _ => "It opens full screen, like any other app, and works with no signal at the gym.",
                }}
            </p>
            <Show when=move || !installed.get()>
                <ol class="tag">{list}</ol>
                <Show when=move || in_app>
                    <p class="link">{js_link().unwrap_or_default()}</p>
                </Show>
            </Show>
            <div class="install-actions">
                <p class="msg" role="status">{move || message.get()}</p>
                <Show when=move || chrome.with(|s| s == "ready")>
                    <button class="primary" on:click=move |_| { let _ = js_prompt(); }>
                        "Install app"
                    </button>
                </Show>
                <Show when=move || in_app>
                    <button class="primary" on:click=copy>"Copy link"</button>
                </Show>
                <Show when=move || carry>
                    <button class="primary" on:click=move |_| message.set(storage::export(state).into())>
                        <Svg icon=Icon::Download />
                        "Export backup"
                    </button>
                </Show>
                // Said where the choice is made, so nobody skips without knowing.
                <Show when=move || first && !in_app && browser.is_some_and(Browser::starts_empty)>
                    <p class="keep">"A plan you make in this browser won't move to the app."</p>
                </Show>
                <button class="quiet" on:click=leave>
                    {if first { "Continue in browser" } else { "Back to Settings" }}
                </button>
            </div>
        </main>
    }
}

/// In Settings, for anyone who skipped the guide or came before it existed.
#[component]
pub fn InstallCard() -> impl IntoView {
    let Guide(guide) = expect_context::<Guide>();
    Browser::here().map(|browser| {
        view! {
            <section class="card">
                <h2 class="card-title">
                    <Svg icon=Icon::AddSquare />
                    "Home screen app"
                </h2>
                <p>
                    "Next Set opens full screen from your home screen, like any other app."
                    {browser
                        .starts_empty()
                        .then_some(" The app keeps its own data, so you'll take a backup file with you.")}
                </p>
                <button on:click=move |_| guide.set(Some(From::Settings))>"Show me how"</button>
            </section>
        }
    })
}
