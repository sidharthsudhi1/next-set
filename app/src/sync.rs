//! Encrypted cloud backup through the coach server's `/sync`. Each pass pulls
//! the stored copy, decrypts it on this phone (`js/vault.js`), merges it with
//! the data here, and uploads the result encrypted again. The phone stays the
//! main copy: everything works offline and backs up when there is signal.

use crate::coach::{Coach, endpoint, response_text, send};
use crate::now_ms;
use engine::data::AppData;
use engine::memory::merge;
use leptos::prelude::*;
use std::time::Duration;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = gtVault)]
    fn seal(code: &str, text: &str, salt: Option<String>) -> Result<js_sys::Promise, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtVault, js_name = open)]
    fn open_sealed(code: &str, sealed: &str) -> Result<js_sys::Promise, JsValue>;
    #[wasm_bindgen(catch, js_namespace = gtVault, js_name = saltOf)]
    fn salt_of(sealed: &str) -> Result<JsValue, JsValue>;
}

/// Waits this long after a change, so a burst of logged sets is one upload.
const DELAY: Duration = Duration::from_secs(15);

#[derive(Clone, PartialEq)]
pub enum Status {
    /// Set up, but nothing has run yet.
    Waiting,
    Working,
    /// Backed up at this time.
    Done(i64),
    Offline,
    Failed(String),
}

#[derive(Clone, Copy)]
pub struct Sync {
    pub status: RwSignal<Status>,
    running: StoredValue<bool>,
    again: StoredValue<bool>,
    timer: StoredValue<Option<TimeoutHandle>>,
    /// The data last confirmed equal to the cloud copy, to skip empty uploads.
    synced: StoredValue<Option<String>>,
    /// `AppData::changed_last_key` as last seen. The app stamps `updated_ms`
    /// when it changes; a merged copy from the cloud sets it without a stamp.
    pub known_key: StoredValue<String>,
}

const SEALED_ELSEWHERE: &str =
    "This backup was made with a different access code, so it can't be opened here.";

async fn promise_text(p: Result<js_sys::Promise, JsValue>) -> Result<String, JsValue> {
    JsFuture::from(p?)
        .await?
        .as_string()
        .ok_or_else(|| JsValue::from_str("not text"))
}

impl Sync {
    pub fn new(known_key: String) -> Self {
        Self {
            status: RwSignal::new(Status::Waiting),
            running: StoredValue::new(false),
            again: StoredValue::new(false),
            timer: StoredValue::new(None),
            synced: StoredValue::new(None),
            known_key: StoredValue::new(known_key),
        }
    }

    fn enabled(coach: Coach) -> bool {
        endpoint("/sync").is_some() && coach.code.with_untracked(Option::is_some)
    }

    /// Backs up a little after the latest change.
    pub fn schedule(&self, state: RwSignal<AppData>, coach: Coach) {
        if !Self::enabled(coach) {
            return;
        }
        if let Some(t) = self.timer.get_value() {
            t.clear();
        }
        let sync = *self;
        let handle = set_timeout_with_handle(
            move || {
                sync.timer.set_value(None);
                sync.run(state, coach);
            },
            DELAY,
        );
        self.timer.set_value(handle.ok());
    }

    /// Runs a waiting backup now, as the app goes to the background.
    pub fn flush(&self, state: RwSignal<AppData>, coach: Coach) {
        if let Some(t) = self.timer.get_value() {
            t.clear();
            self.timer.set_value(None);
            self.run(state, coach);
        }
    }

    pub fn run(&self, state: RwSignal<AppData>, coach: Coach) {
        let Some(code) = coach.code.get_untracked() else {
            return;
        };
        if endpoint("/sync").is_none() {
            return;
        }
        if self.running.get_value() {
            self.again.set_value(true);
            return;
        }
        self.running.set_value(true);
        self.status.set(Status::Working);
        let sync = *self;
        leptos::task::spawn_local(async move {
            let status = match sync.pass(state, &code).await {
                Ok(()) => Status::Done(now_ms()),
                Err(s) => s,
            };
            sync.status.set(status);
            sync.running.set_value(false);
            if sync.again.get_value() {
                sync.again.set_value(false);
                sync.run(state, coach);
            }
        });
    }

    async fn pass(&self, state: RwSignal<AppData>, code: &str) -> Result<(), Status> {
        let url = endpoint("/sync").ok_or(Status::Waiting)?;
        let got = send("GET", &url, code, None, None)
            .await
            .map_err(|_| Status::Offline)?;
        let remote = match got.status() {
            200 => Some(response_text(&got).await.ok_or(Status::Offline)?),
            204 => None,
            s => return Err(failed(s)),
        };

        let mut salt = None;
        if let Some(sealed) = remote {
            salt = salt_of(&sealed).ok().and_then(|s| s.as_string());
            let plain = promise_text(open_sealed(code, &sealed))
                .await
                .map_err(|_| Status::Failed(SEALED_ELSEWHERE.into()))?;
            let cloud = AppData::from_json(&plain).map_err(Status::Failed)?;
            let local = state.get_untracked();
            let merged = merge(&local, &cloud, now_ms());
            if merged != local {
                self.known_key.set_value(merged.changed_last_key());
                state.set(merged.clone());
            }
            if merged == cloud {
                self.synced.set_value(Some(merged.to_json()));
                return Ok(());
            }
        }

        let json = state.with_untracked(AppData::to_json);
        if self
            .synced
            .with_value(|s| s.as_deref() == Some(json.as_str()))
        {
            return Ok(());
        }
        upload(&url, code, &json, salt).await?;
        self.synced.set_value(Some(json));
        Ok(())
    }

    /// Deletes everything and starts again. With `cloud`, the cloud copy is
    /// first replaced by empty data, without merging, so the old data can't
    /// come back; if that fails, nothing is deleted. Without it, this phone
    /// forgets the access code, so the cloud copy is kept but not merged in.
    pub async fn reset(
        &self,
        state: RwSignal<AppData>,
        coach: Coach,
        cloud: bool,
    ) -> Result<(), String> {
        let fresh = AppData::default();
        match coach.code.get_untracked() {
            Some(code) if cloud => {
                let url = endpoint("/sync").ok_or("Cloud backup isn't set up in this build.")?;
                if self.running.get_value() {
                    return Err("A backup is running. Try again in a moment.".into());
                }
                if let Some(t) = self.timer.get_value() {
                    t.clear();
                    self.timer.set_value(None);
                }
                let before = self.status.get_untracked();
                self.running.set_value(true);
                self.status.set(Status::Working);
                let result = upload(&url, &code, &fresh.to_json(), None).await;
                self.running.set_value(false);
                self.again.set_value(false);
                if result.is_err() {
                    self.status.set(before);
                    self.schedule(state, coach);
                    return Err(
                        "Couldn't delete the cloud backup, so nothing was deleted. Try again when you're online."
                            .into(),
                    );
                }
                self.status.set(Status::Done(now_ms()));
            }
            code => {
                if code.is_some() {
                    coach.forget_code();
                }
                // Not stamped as a change: entering the code again has to
                // bring the cloud's plan back, not empty it.
                self.known_key.set_value(fresh.changed_last_key());
            }
        }
        state.set(fresh);
        Ok(())
    }
}

/// Encrypts `json` and stores it as the cloud copy.
async fn upload(url: &str, code: &str, json: &str, salt: Option<String>) -> Result<(), Status> {
    let sealed = promise_text(seal(code, json, salt))
        .await
        .map_err(|_| Status::Failed("This browser couldn't encrypt the backup.".into()))?;
    let put = send("PUT", url, code, Some(&sealed), None)
        .await
        .map_err(|_| Status::Offline)?;
    match put.status() {
        200 | 204 => Ok(()),
        s => Err(failed(s)),
    }
}

fn failed(status: u16) -> Status {
    Status::Failed(match status {
        401 => "The access code was not accepted. Forget it in the Coach tab and enter it again."
            .into(),
        403 => "This copy of the app is not allowed to use your coach server.".into(),
        413 => "Your data is too large for the cloud backup. Export a backup file instead.".into(),
        501 => "Cloud backup isn't set up on your coach server yet.".into(),
        s => format!("The backup didn't go through (error {s}). It will try again."),
    })
}
