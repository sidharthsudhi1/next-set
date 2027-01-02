//! The choice between kilograms and pounds, and the unit the screens read.

use engine::data::AppData;
use engine::units::Units;
use leptos::prelude::*;

/// The athlete's unit, changing only when they switch.
pub fn units(state: RwSignal<AppData>) -> Memo<Units> {
    Memo::new(move |_| state.with(|d| d.settings.units))
}

/// Applies as soon as it is tapped. Stored weights don't change.
#[component]
pub fn UnitsPicker() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let current = units(state);
    let choices = Units::ALL
        .into_iter()
        .map(|u| {
            view! {
                <button
                    type="button"
                    aria-pressed=move || (current.get() == u).to_string()
                    on:click=move |_| state.update(|d| d.settings.units = u)
                >
                    {u.label()}
                </button>
            }
        })
        .collect_view();
    view! {
        <div class="seg" role="group" aria-label="Units">
            {choices}
        </div>
    }
}
