//! Talking to the coach server (`worker/`): the access code kept on this
//! phone, and turns of the agentic coach, one `/agent` call per step, with a
//! label for each. Every exchange is saved in the app data (so it is backed up
//! and survives a reload), with the notes the turn made. A Worker from before
//! `/agent` gets the older path: the reply streamed in from `/coach`, then the
//! notes updated by `/memory`.

use crate::{fmt_date, now_ms, this_week};
use engine::agent::tools::NoteOp;
use engine::agent::turn::{Next, Outcome, TOO_LONG, Turn};
use engine::data::AppData;
use engine::memory::{ChatMessage, Speaker};
use leptos::prelude::*;
use std::time::Duration;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AbortController, AbortSignal, Headers, ReadableStreamDefaultReader, Request, RequestInit,
    Response, TextDecodeOptions, TextDecoder,
};

/// The proxy's address, fixed when the app is built (`COACH_URL`).
const URL: Option<&str> = option_env!("COACH_URL");
/// Kept apart from the app data, so backups never contain it.
const CODE_KEY: &str = "gym-trainer-coach-code";
/// The proxy accepts at most 12 messages of 2,000 characters.
const HISTORY: usize = 11;
const MESSAGE_CHARS: usize = 2_000;
/// How long one `/agent` call may take.
const CALL: Duration = Duration::from_secs(25);

/// How long to wait before the one retry of a turn.
const PAUSE_MS: i32 = 1_500;

pub use engine::agent::Mode;

/// What the review and check-in buttons ask.
pub const REVIEW: &str = "Review my last workout.";
pub const CHECKIN: &str = "Give me my weekly check-in.";

/// Shared coach state, so a reply keeps streaming while you switch tabs.
#[derive(Clone, Copy)]
pub struct Coach {
    /// The reply coming in: `Some("")` until the first words arrive.
    pub pending: RwSignal<Option<String>>,
    /// What the coach is doing in a turn, such as "Looking at your week…".
    pub progress: RwSignal<Option<String>>,
    /// This session's failures, each shown under the message it answers (by id).
    pub errors: RwSignal<Vec<(String, String)>>,
    pub busy: RwSignal<bool>,
    pub code: RwSignal<Option<String>>,
    /// Counts questions and stops, so an answer to a stopped one is dropped.
    turn: StoredValue<u32>,
    /// Ends the call in flight.
    call: StoredValue<Option<AbortController>, LocalStorage>,
}

fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

pub fn configured() -> bool {
    URL.is_some_and(|u| !u.is_empty())
}

/// Another address on the coach server, such as "/sync", or None when the
/// build has no coach.
pub fn endpoint(path: &str) -> Option<String> {
    URL.and_then(|u| u.strip_suffix("/coach"))
        .map(|base| format!("{base}{path}"))
}

/// A unique id for a note or message: the time, then random digits.
pub fn new_id() -> String {
    format!(
        "{:x}-{:06x}",
        now_ms(),
        (js_sys::Math::random() * 16_777_216.0) as u32
    )
}

impl Coach {
    pub fn new() -> Self {
        let code = storage()
            .and_then(|s| s.get_item(CODE_KEY).ok().flatten())
            .filter(|c| !c.is_empty());
        Self {
            pending: RwSignal::new(None),
            progress: RwSignal::new(None),
            errors: RwSignal::new(Vec::new()),
            busy: RwSignal::new(false),
            code: RwSignal::new(code),
            turn: StoredValue::new(0),
            call: StoredValue::new_local(None),
        }
    }

    pub fn save_code(&self, code: &str) {
        let code = code.trim();
        if code.is_empty() {
            return;
        }
        if let Some(s) = storage() {
            let _ = s.set_item(CODE_KEY, code);
        }
        self.code.set(Some(code.to_string()));
    }

    pub fn forget_code(&self) {
        if let Some(s) = storage() {
            let _ = s.remove_item(CODE_KEY);
        }
        self.code.set(None);
    }

    /// Sends `text` and shows the answer when the turn ends. Does nothing
    /// while an answer is still coming, or before an access code is saved.
    pub fn ask(&self, mode: Mode, text: &str, state: RwSignal<AppData>) {
        let text = text.trim();
        if text.is_empty()
            || !configured()
            || self.code.with_untracked(Option::is_none)
            || self.busy.get_untracked()
        {
            return;
        }
        let asked_id = new_id();
        state.update(|d| {
            d.coach.add_message(ChatMessage {
                id: asked_id.clone(),
                at_ms: now_ms(),
                from: Speaker::Athlete,
                text: text.to_string(),
            })
        });
        self.answer(mode, text, asked_id, state);
    }

    /// Asks the last question again, when it has no answer.
    pub fn retry(&self, state: RwSignal<AppData>) {
        let last = state.with_untracked(|d| d.coach.chat.last().cloned());
        let Some(m) = last.filter(|m| m.from == Speaker::Athlete) else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        let mode = match m.text.as_str() {
            REVIEW => Mode::Review,
            CHECKIN => Mode::Checkin,
            _ => Mode::Chat,
        };
        self.errors.update(|e| e.retain(|(id, _)| *id != m.id));
        self.answer(mode, &m.text, m.id, state);
    }

    /// Ends the turn now. Its question stays, to try again.
    pub fn stop(&self) {
        self.turn.update_value(|n| *n += 1);
        if let Some(call) = self.call.try_update_value(Option::take).flatten() {
            call.abort();
        }
        self.pending.set(None);
        self.progress.set(None);
        self.busy.set(false);
    }

    /// Answers the question saved last in the chat, as `asked_id`.
    fn answer(&self, mode: Mode, text: &str, asked_id: String, state: RwSignal<AppData>) {
        let (Some(url), Some(code)) = (URL.filter(|u| !u.is_empty()), self.code.get_untracked())
        else {
            return;
        };
        // The data as it was before the question, which the turn adds itself.
        let mut before = state.get_untracked();
        before.coach.chat.retain(|m| m.id != asked_id);
        // For a Worker without /agent: the conversation so far, from the
        // saved chat, then the new question.
        let chat = &before.coach.chat;
        let mut history: Vec<(&str, String)> = chat[chat.len().saturating_sub(HISTORY)..]
            .iter()
            .map(|m| match m.from {
                Speaker::Athlete => ("user", m.text.clone()),
                Speaker::Coach => ("assistant", m.text.clone()),
            })
            .collect();
        history.push(("user", text.to_string()));
        // The proxy wants the conversation to start with the athlete.
        let start = history
            .iter()
            .position(|(role, _)| *role == "user")
            .unwrap_or(0);
        let messages: Vec<serde_json::Value> = history[start..]
            .iter()
            .map(|(role, content)| {
                serde_json::json!({ "role": role, "content": content.chars().take(MESSAGE_CHARS).collect::<String>() })
            })
            .collect();
        let context = engine::coach::context(&before, now_ms(), this_week(), &fmt_date);
        let body =
            serde_json::json!({ "mode": mode.as_str(), "context": context, "messages": messages })
                .to_string();
        let turn = Turn::start(mode, text, &before, now_ms(), this_week(), &fmt_date);
        self.turn.update_value(|n| *n += 1);
        let this = self.turn.get_value();
        self.busy.set(true);
        let coach = *self;
        let question = text.to_string();
        leptos::task::spawn_local(async move {
            if coach.agent(&code, turn, &asked_id, state).await {
                return;
            }
            coach.pending.set(Some(String::new()));
            let streamed = stream(url, &code, &body, |delta| {
                if coach.turn.get_value() != this {
                    return;
                }
                coach.pending.update(|p| {
                    if let Some(p) = p {
                        p.push_str(delta);
                    }
                });
            })
            .await;
            if coach.turn.get_value() != this {
                return;
            }
            let reply = coach.pending.get_untracked().unwrap_or_default();
            coach.pending.set(None);
            let failure = match streamed {
                Err(e) => Some(e),
                Ok(()) if reply.trim().is_empty() => {
                    Some("The coach sent an empty reply. Try again.".to_string())
                }
                Ok(()) => None,
            };
            if let Some(text) = failure {
                coach.errors.update(|e| e.push((asked_id, text)));
                coach.busy.set(false);
                return;
            }
            state.update(|d| {
                d.coach.add_message(ChatMessage {
                    id: new_id(),
                    at_ms: now_ms(),
                    from: Speaker::Coach,
                    text: reply.clone(),
                })
            });
            coach.busy.set(false);
            remember(&code, &question, &reply, state).await;
        });
    }

    /// Runs a turn on `/agent`, one call at a time, and saves what it ends
    /// with. False when the Worker has no `/agent`, so nothing ran.
    async fn agent(
        &self,
        code: &str,
        (mut turn, mut next): (Turn, Next),
        asked_id: &str,
        state: RwSignal<AppData>,
    ) -> bool {
        let Some(url) = endpoint("/agent") else {
            return false;
        };
        let this = self.turn.get_value();
        let mut first = true;
        // One retry a turn: a dropped connection or a busy model service is
        // often over in a second.
        let mut retry = true;
        loop {
            match next {
                Next::Call(call) => {
                    self.progress.set(Some(call.label));
                    let body = call.body.to_string();
                    let mut reply = self.post(&url, code, &body).await;
                    if retry && matches!(reply, Err(Failure::Passing(_))) {
                        retry = false;
                        pause(PAUSE_MS).await;
                        if self.turn.get_value() == this {
                            reply = self.post(&url, code, &body).await;
                        }
                    }
                    // Stopped, so nothing of this turn is saved.
                    if self.turn.get_value() != this {
                        return true;
                    }
                    let reply = reply.map_err(Failure::text);
                    if first && matches!(reply, Ok(None)) {
                        self.progress.set(None);
                        return false;
                    }
                    first = false;
                    let reply = reply.and_then(|v| v.ok_or_else(|| status_message(404)));
                    next = state.with_untracked(|d| {
                        turn.resume(d, now_ms(), this_week(), &fmt_date, reply)
                    });
                }
                Next::Done(outcome) => {
                    state.update(|d| save(d, outcome));
                    break;
                }
                Next::Failed { error, .. } => {
                    self.errors
                        .update(|e| e.push((asked_id.to_string(), error)));
                    break;
                }
            }
        }
        self.progress.set(None);
        self.busy.set(false);
        true
    }
}

/// Why a call to `/agent` failed, for the athlete.
enum Failure {
    /// Likely to work a moment later.
    Passing(String),
    Lasting(String),
}

impl Failure {
    fn text(self) -> String {
        match self {
            Failure::Passing(t) | Failure::Lasting(t) => t,
        }
    }
}

async fn pause(ms: i32) {
    let done = js_sys::Promise::new(&mut |resolve, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
    });
    let _ = JsFuture::from(done).await;
}

/// Saves what a turn ended with, all at once: the notes it made, and the reply
/// with its change written as the older path writes one, for `ProposalCard`.
fn save(d: &mut AppData, outcome: Outcome) {
    let now = now_ms();
    // A note change that no longer fits (the notes changed during the turn)
    // is dropped.
    for op in outcome.notes {
        match op {
            NoteOp::Add(text) => {
                let _ = d.coach.add_note(&text, now, &mut new_id);
            }
            NoteOp::Update { id, text } => {
                let _ = d.coach.update_note(&id, &text, now);
            }
            NoteOp::Forget(id) => d.coach.forget_note(&id, now),
        }
    }
    let mut text = outcome.reply;
    if let Some(change) = outcome.change {
        text.push_str(&format!("\n<change>{}</change>", change.to_json()));
    }
    d.coach.add_message(ChatMessage {
        id: new_id(),
        at_ms: now,
        from: Speaker::Coach,
        text,
    });
}

impl Coach {
    /// POSTs one step of a turn to `/agent`, giving up after 25 s: the answer,
    /// None when the Worker has no `/agent`, or why it failed.
    async fn post(
        &self,
        url: &str,
        code: &str,
        body: &str,
    ) -> Result<Option<serde_json::Value>, Failure> {
        let offline = || Failure::Passing(OFFLINE.to_string());
        let controller = AbortController::new().map_err(|_| offline())?;
        let signal = controller.signal();
        self.call.set_value(Some(controller.clone()));
        let timer = set_timeout_with_handle(move || controller.abort(), CALL).ok();
        let response = send("POST", url, code, Some(body), Some(&signal)).await;
        // Read before the timer stops, so an answer that stalls times out too.
        let text = match &response {
            Ok(r) if r.ok() => response_text(r).await,
            _ => None,
        };
        if let Some(t) = timer {
            t.clear();
        }
        if signal.aborted() {
            return Err(Failure::Lasting(TOO_LONG.into()));
        }
        let response = response.map_err(|_| offline())?;
        match response.status() {
            404 => Ok(None),
            status @ 500.. => Err(Failure::Passing(status_message(status))),
            status if !response.ok() => Err(Failure::Lasting(status_message(status))),
            _ => text
                .and_then(|t| serde_json::from_str(&t).ok())
                .map(Some)
                .ok_or_else(|| Failure::Passing(UNREADABLE.to_string())),
        }
    }
}

/// Asks the coach server to update the notes from this exchange. Failing is
/// harmless: the notes just stay as they were.
async fn remember(code: &str, question: &str, reply: &str, state: RwSignal<AppData>) {
    let Some(url) = endpoint("/memory") else {
        return;
    };
    let notes: Vec<String> =
        state.with_untracked(|d| d.coach.live_notes().map(|n| n.text.clone()).collect());
    let clip = |t: &str| t.chars().take(MESSAGE_CHARS).collect::<String>();
    // The notes are about the athlete, not the change the coach proposed.
    let reply = engine::change::visible(reply);
    let reply = reply.as_str();
    let body = serde_json::json!({
        "date": fmt_date(now_ms()),
        "notes": notes,
        "exchange": [
            { "role": "user", "content": clip(question) },
            { "role": "assistant", "content": clip(reply) },
        ],
    })
    .to_string();
    let Ok(response) = send("POST", &url, code, Some(&body), None).await else {
        return;
    };
    if !response.ok() {
        return;
    }
    let Some(text) = response_text(&response).await else {
        return;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let Some(list) = json["notes"].as_array() else {
        return;
    };
    let texts: Vec<String> = list
        .iter()
        .filter_map(|n| n.as_str().map(str::to_string))
        .collect();
    state.update(|d| d.coach.apply_notes(&texts, now_ms(), &mut new_id));
}

/// One request to the coach server with the access code. `signal` can stop it.
pub async fn send(
    method: &str,
    url: &str,
    code: &str,
    body: Option<&str>,
    signal: Option<&AbortSignal>,
) -> Result<Response, JsValue> {
    let headers = Headers::new()?;
    if body.is_some() {
        headers.set("Content-Type", "application/json")?;
    }
    headers.set("X-Coach-Code", code)?;
    let init = RequestInit::new();
    init.set_method(method);
    init.set_headers(&headers);
    if let Some(body) = body {
        init.set_body(&JsValue::from_str(body));
    }
    init.set_signal(signal);
    let request = Request::new_with_str_and_init(url, &init)?;
    Ok(JsFuture::from(window().fetch_with_request(&request))
        .await?
        .unchecked_into())
}

pub async fn response_text(response: &Response) -> Option<String> {
    JsFuture::from(response.text().ok()?)
        .await
        .ok()?
        .as_string()
}

fn status_message(status: u16) -> String {
    match status {
        401 => {
            "The access code was not accepted. Tap Forget access code and enter it again.".into()
        }
        403 => "This copy of the app is not allowed to use the coach.".into(),
        429 => "That's a lot of questions in a minute. Try again shortly.".into(),
        _ => format!("The coach couldn't answer just now (error {status}). Try again."),
    }
}

const OFFLINE: &str = "The coach needs an internet connection. Try again when you're online.";
const UNREADABLE: &str = "The coach sent an answer the app couldn't read. Try again.";

/// POSTs to the proxy and hands each piece of the streamed answer to `on_delta`.
async fn stream(url: &str, code: &str, body: &str, on_delta: impl Fn(&str)) -> Result<(), String> {
    let fail = |_: JsValue| OFFLINE.to_string();
    let response = send("POST", url, code, Some(body), None)
        .await
        .map_err(fail)?;
    if !response.ok() {
        return Err(status_message(response.status()));
    }
    let reader: ReadableStreamDefaultReader = response
        .body()
        .ok_or_else(|| OFFLINE.to_string())?
        .get_reader()
        .unchecked_into();
    let decoder = TextDecoder::new().map_err(fail)?;
    let options = TextDecodeOptions::new();
    options.set_stream(true);
    let mut buffer = String::new();
    loop {
        let chunk = JsFuture::from(reader.read()).await.map_err(fail)?;
        let done = js_sys::Reflect::get(&chunk, &JsValue::from_str("done"))
            .ok()
            .and_then(|d| d.as_bool())
            .unwrap_or(true);
        if done {
            return Ok(());
        }
        let value = js_sys::Reflect::get(&chunk, &JsValue::from_str("value")).map_err(fail)?;
        let text = decoder
            .decode_with_buffer_source_and_options(&value.unchecked_into(), &options)
            .map_err(fail)?;
        buffer.push_str(&text.replace('\r', ""));
        // Server-sent events end with a blank line; each "data:" line holds one piece.
        while let Some(end) = buffer.find("\n\n") {
            let event: String = buffer.drain(..end + 2).collect();
            for data in event.lines().filter_map(|l| l.strip_prefix("data:")) {
                let data = data.trim();
                if data == "[DONE]" {
                    return Ok(());
                }
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(data)
                    && let Some(piece) = json["choices"][0]["delta"]["content"].as_str()
                {
                    on_delta(piece);
                }
            }
        }
    }
}
