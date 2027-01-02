//! Height, in centimetres or in feet and inches. Only used to tell when
//! losing weight doesn't suit someone.

use crate::units::units;
use engine::data::AppData;
use engine::log::fmt_kg;
use engine::units::Units;
use leptos::prelude::*;

/// What is typed, kept apart for each unit, so feet are never read as
/// centimetres after a switch.
#[derive(Clone, Copy)]
pub struct Height {
    cm: RwSignal<String>,
    feet: RwSignal<String>,
    inches: RwSignal<String>,
}

fn tenth(value: f32) -> f32 {
    (value * 10.0).round() / 10.0
}

impl Height {
    pub fn new(stored: Option<f32>) -> Self {
        let height = Self {
            cm: RwSignal::new(String::new()),
            feet: RwSignal::new(String::new()),
            inches: RwSignal::new(String::new()),
        };
        height.show(stored, Units::Metric);
        height.show(stored, Units::Imperial);
        height
    }

    /// Puts a stored height in the fields of `units`.
    pub fn show(self, stored: Option<f32>, units: Units) {
        let length = stored.map(|cm| tenth(units.from_cm(cm)));
        match units {
            Units::Metric => self.cm.set(length.map(fmt_kg).unwrap_or_default()),
            Units::Imperial => {
                let feet = length.map(|inches| (inches / 12.0).floor());
                let rest = length.zip(feet).map(|(all, feet)| tenth(all - feet * 12.0));
                self.feet.set(feet.map(fmt_kg).unwrap_or_default());
                self.inches.set(rest.map(fmt_kg).unwrap_or_default());
            }
        }
    }

    /// As stored, `None` when left empty, or what to enter instead.
    pub fn read(self, units: Units) -> Result<Option<f32>, String> {
        let text = |field: RwSignal<String>| field.get_untracked().trim().replace(',', ".");
        let length = match units {
            Units::Metric => {
                let cm = text(self.cm);
                if cm.is_empty() {
                    return Ok(None);
                }
                cm.parse::<f32>().ok()
            }
            Units::Imperial => {
                let (feet, inches) = (text(self.feet), text(self.inches));
                if feet.is_empty() && inches.is_empty() {
                    return Ok(None);
                }
                // Feet alone may be half typed: a round height needs a 0.
                feet.parse::<u8>()
                    .ok()
                    .zip(
                        inches
                            .parse::<f32>()
                            .ok()
                            .filter(|i| (0.0..12.0).contains(i)),
                    )
                    .map(|(feet, inches)| f32::from(feet) * 12.0 + inches)
            }
        };
        length
            .map(|l| units.to_cm(tenth(l)))
            .filter(|cm| (100.0..=250.0).contains(cm))
            .map(Some)
            .ok_or_else(|| {
                match units {
                    Units::Metric => "Enter your height in cm, like 175.",
                    Units::Imperial => "Enter your height in feet and inches, like 5 and 9.",
                }
                .into()
            })
    }
}

/// The fields for the athlete's unit. `on_change` runs once one is filled in.
#[component]
pub fn HeightField(
    height: Height,
    #[prop(optional, into)] on_change: Option<Callback<()>>,
) -> impl IntoView {
    let units = units(expect_context::<RwSignal<AppData>>());
    let field = move |label: &'static str, text: RwSignal<String>| {
        view! {
            <label>
                {label}
                <input
                    type="text"
                    inputmode="decimal"
                    autocomplete="off"
                    prop:value=move || text.get()
                    on:input:target=move |ev| text.set(ev.target().value())
                    on:change=move |_| {
                        if let Some(done) = on_change {
                            done.run(());
                        }
                    }
                />
            </label>
        }
    };
    view! {
        <div class="row">
            {move || match units.get() {
                Units::Metric => field("Height in cm", height.cm).into_any(),
                Units::Imperial => {
                    (field("Height, feet", height.feet), field("Height, inches", height.inches))
                        .into_any()
                }
            }}
        </div>
        <p class="muted hint">"Height is only used to check that losing weight suits you."</p>
    }
}
