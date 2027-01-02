//! Saving to the phone (localStorage) and JSON backup files.

use engine::data::AppData;
use leptos::prelude::*;
use std::time::Duration;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

pub const KEY: &str = "gym-trainer";
/// Saved data that can't be read is parked here instead of being overwritten.
const RESCUE_KEY: &str = "gym-trainer-unreadable";
/// Set once the home screen guide is skipped or done, on this phone only.
const GUIDE_KEY: &str = "gym-trainer-install-guide";

fn local() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

pub fn load() -> AppData {
    let Some(store) = local() else {
        return AppData::default();
    };
    let Some(json) = store.get_item(KEY).ok().flatten() else {
        return AppData::default();
    };
    AppData::from_json(&json).unwrap_or_else(|err| {
        leptos::logging::error!("saved data unreadable, kept under {RESCUE_KEY}: {err}");
        let _ = store.set_item(RESCUE_KEY, &json);
        AppData::default()
    })
}

pub fn save(data: &AppData) {
    if let Some(store) = local()
        && store.set_item(KEY, &data.to_json()).is_err()
    {
        leptos::logging::error!("could not save: storage full or blocked");
    }
}

/// Asks the browser not to clear our data when the device is short on space.
pub fn request_persistence(result: RwSignal<Option<bool>>) {
    leptos::task::spawn_local(async move {
        let granted = match window().navigator().storage().persist() {
            Ok(promise) => JsFuture::from(promise)
                .await
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            Err(_) => false,
        };
        result.set(Some(granted));
    });
}

pub fn guide_seen() -> bool {
    local().is_some_and(|s| s.get_item(GUIDE_KEY).ok().flatten().is_some())
}

pub fn set_guide_seen() {
    if let Some(store) = local() {
        let _ = store.set_item(GUIDE_KEY, "seen");
    }
}

/// Saves a backup file and notes when. Returns what to tell the lifter.
pub fn export(state: RwSignal<AppData>) -> &'static str {
    match state.with_untracked(download_backup) {
        Ok(()) => {
            state.update(|d| d.last_backup_ms = Some(crate::now_ms()));
            "Backup saved."
        }
        Err(_) => "Export failed.",
    }
}

/// Downloads all data as a dated JSON file.
fn download_backup(data: &AppData) -> Result<(), JsValue> {
    let parts = js_sys::Array::of1(&JsValue::from_str(&data.to_json()));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("application/json");
    let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;
    let link: web_sys::HtmlAnchorElement = document().create_element("a")?.unchecked_into();
    link.set_href(&url);
    link.set_download(&format!("zero-one-backup-{}.json", today_iso()));
    link.click();
    // Revoke later: revoking straight away can cancel the download in some browsers.
    set_timeout(
        move || {
            let _ = web_sys::Url::revoke_object_url(&url);
        },
        Duration::from_secs(10),
    );
    Ok(())
}

fn today_iso() -> String {
    let d = js_sys::Date::new_0();
    format!(
        "{:04}-{:02}-{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date()
    )
}

pub async fn read_backup(file: web_sys::File) -> Result<AppData, String> {
    let text = JsFuture::from(file.text())
        .await
        .map_err(|_| "Could not read the file.".to_string())?;
    let json = text.as_string().ok_or("Could not read the file.")?;
    AppData::from_json(&json)
}
