//! Bottom sheet on a native `<dialog>`: it traps focus, closes on Escape and
//! hides the page behind it from screen readers. anime.js slides it in and out.
//! The contents exist only while the sheet is showing, so they don't re-render
//! on every logged set while closed.

use crate::fx::{sheet_in, sheet_out};
use crate::icons::{Icon, Svg};
use leptos::{html::Dialog, prelude::*};
use wasm_bindgen::JsValue;

#[component]
pub fn Sheet(
    open: RwSignal<bool>,
    /// May change while open, as the exercise sheet's does.
    #[prop(into)]
    title: Signal<&'static str>,
    /// Extra classes on the dialog, such as "review" for a full-height sheet.
    #[prop(optional)]
    class: &'static str,
    children: ChildrenFn,
) -> impl IntoView {
    let dialog = NodeRef::<Dialog>::new();
    // True from opening until the closing slide ends.
    let shown = RwSignal::new(false);
    let panel = NodeRef::<leptos::html::Div>::new();
    let heading_id = format!(
        "sheet-{}",
        title.get_untracked().to_lowercase().replace(' ', "-")
    );
    let labelled_by = heading_id.clone();

    Effect::new(move |_| {
        let want = open.get();
        let (Some(d), Some(p)) = (dialog.get(), panel.get()) else {
            return;
        };
        if want && !d.open() {
            shown.set(true);
            let _ = d.show_modal();
            sheet_in(&p);
        } else if !want && d.open() {
            sheet_out(&p, move || {
                d.close();
                shown.set(false);
            });
        }
    });

    view! {
        <dialog
            class=format!("sheet {class}")
            node_ref=dialog
            aria-labelledby=labelled_by
            // Escape: let the sheet slide out instead of vanishing.
            on:cancel=move |ev: web_sys::Event| {
                ev.prevent_default();
                open.set(false);
            }
            // A tap on the dimmed backdrop lands on the dialog itself.
            on:click=move |ev| {
                if let (Some(d), Some(t)) = (dialog.get_untracked(), ev.target())
                    && JsValue::from(t) == JsValue::from(d)
                {
                    open.set(false);
                }
            }
        >
            <div class="sheet-panel" node_ref=panel>
                <div class="sheet-head">
                    // Focus lands here, so the title is read out first and no
                    // ring shows around Close.
                    <h2 id=heading_id tabindex="-1" autofocus>{title}</h2>
                    <button class="icon-btn" aria-label="Close" on:click=move |_| open.set(false)>
                        <Svg icon=Icon::Close />
                    </button>
                </div>
                {move || shown.get().then(|| children())}
            </div>
        </dialog>
    }
}
