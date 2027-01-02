//! Settings: units, encrypted cloud backup, the coach's notes, backup files,
//! storage status and reset.

use crate::coach::{Coach, configured, endpoint};
use crate::coach_tab::CodeForm;
use crate::icons::{Icon, Svg};
use crate::sync::{Status, Sync};
use crate::units::UnitsPicker;
use crate::workout_tab::Summary;
use crate::{Persisted, RestTimer, Tab, fmt_date, fmt_when, now_ms, storage};
use engine::data::AppData;
use leptos::prelude::*;

#[component]
fn CloudBackup() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let coach = expect_context::<Coach>();
    let sync = expect_context::<Sync>();
    if !configured() || endpoint("/sync").is_none() {
        return view! {
            <section class="card">
                <h2 class="card-title">
                    <Svg icon=Icon::Cloud />
                    "Cloud backup"
                </h2>
                <p class="muted">"Cloud backup needs the coach server, which isn't set up in this build."</p>
            </section>
        }
        .into_any();
    }
    let status = move || match sync.status.get() {
        Status::Waiting => "Not backed up yet.".to_string(),
        Status::Working => "Backing up…".to_string(),
        Status::Done(ms) => format!("Backed up {}.", fmt_when(ms)),
        Status::Offline => {
            "Offline. Your data is safe on this phone and backs up when you're online.".to_string()
        }
        Status::Failed(why) => why,
    };
    view! {
        <section class="card">
            <h2 class="card-title">
                <Svg icon=Icon::Cloud />
                "Cloud backup"
            </h2>
            <p>
                "Everything backs up to your coach server, encrypted on this phone with your access code. On a new phone, enter the same code to restore it."
            </p>
            <Show when=move || coach.code.get().is_some()>
                <p
                    class="sync-status"
                    class:bad=move || matches!(sync.status.get(), Status::Failed(_) | Status::Offline)
                    role="status"
                >
                    {status}
                </p>
                <div class="row">
                    <button
                        disabled=move || sync.status.get() == Status::Working
                        on:click=move |_| sync.run(state, coach)
                    >
                        "Back up now"
                    </button>
                </div>
                <p class="muted fine">
                    "Keep your access code in your password manager. Without it nobody can open this backup, not even you."
                </p>
            </Show>
        </section>
        <Show when=move || coach.code.get().is_none()>
            <CodeForm />
        </Show>
    }
    .into_any()
}

#[component]
fn CoachNotes() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let notes = Memo::new(move |_| {
        state.with(|d| {
            d.coach
                .live_notes()
                .map(|n| (n.id.clone(), n.text.clone(), n.updated_ms))
                .collect::<Vec<_>>()
        })
    });
    let list = move || {
        let notes = notes.get();
        if notes.is_empty() {
            return view! {
                <p class="muted">
                    "No notes yet. As you chat, the coach saves lasting facts here, like an injury, a schedule limit or a preference."
                </p>
            }
            .into_any();
        }
        let items = notes
            .into_iter()
            .map(|(id, text, ms)| {
                let label = format!("Forget: {text}");
                view! {
                    <li>
                        <span class="note-text">
                            {text}
                            <small>{fmt_date(ms)}</small>
                        </span>
                        <button
                            class="small"
                            aria-label=label
                            on:click=move |_| state.update(|d| d.coach.forget_note(&id, now_ms()))
                        >
                            "Forget"
                        </button>
                    </li>
                }
            })
            .collect_view();
        view! { <ul class="notes">{items}</ul> }.into_any()
    };
    view! {
        <section class="card">
            <h2 class="card-title">
                <Svg icon=Icon::Message />
                "Coach notes"
            </h2>
            <p class="muted">
                "The coach reads these before every answer. Forget anything that's wrong or out of date."
            </p>
            {list}
        </section>
    }
}

#[component]
fn Reset() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let coach = expect_context::<Coach>();
    let sync = expect_context::<Sync>();
    let tab = expect_context::<RwSignal<Tab>>();
    let summary = expect_context::<RwSignal<Option<Summary>>>();
    let timer = expect_context::<RestTimer>();
    let asking = RwSignal::new(false);
    let cloud = RwSignal::new(true);
    let busy = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let has_cloud = move || coach.code.with(Option::is_some) && endpoint("/sync").is_some();

    let delete = move |_| {
        busy.set(true);
        message.set(String::new());
        let cloud = has_cloud() && cloud.get_untracked();
        leptos::task::spawn_local(async move {
            match sync.reset(state, coach, cloud).await {
                Ok(()) => {
                    timer.stop();
                    summary.set(None);
                    tab.set(Tab::Program);
                    asking.set(false);
                    message
                        .set("Everything is deleted. Make a new plan in the Program tab.".into());
                }
                Err(why) => message.set(why),
            }
            busy.set(false);
        });
    };

    view! {
        <section class="card">
            <h2 class="card-title">
                <Svg icon=Icon::Trash />
                "Reset"
            </h2>
            <p class="muted">
                "Delete your plan, workouts, measurements, coach notes and chat, and start again from the first screen."
            </p>
            <button class="danger" on:click=move |_| asking.set(true)>
                "Reset all data"
            </button>
            <Show when=move || asking.get()>
                <div class="warn">
                    <p>
                        <strong>"This can't be undone."</strong>
                        " Export a backup file first if you might want any of it."
                    </p>
                    <Show when=has_cloud>
                        <label class="check">
                            <input
                                type="checkbox"
                                prop:checked=move || cloud.get()
                                on:change:target=move |ev| cloud.set(ev.target().checked())
                            />
                            "Also delete the cloud backup"
                        </label>
                        <p>
                            {move || {
                                if cloud.get() {
                                    "Your access code stays, so the coach and cloud backup carry on from the fresh start."
                                } else {
                                    "The cloud copy stays. This phone forgets your access code, so the coach and cloud backup are off until you enter it again, and that brings the old data back."
                                }
                            }}
                        </p>
                    </Show>
                    <div class="row">
                        <button class="danger" disabled=move || busy.get() on:click=delete>
                            {move || if busy.get() { "Deleting…" } else { "Delete everything" }}
                        </button>
                        <button on:click=move |_| asking.set(false)>"Cancel"</button>
                    </div>
                </div>
            </Show>
            <p class="msg" role="status">
                {move || message.get()}
            </p>
        </section>
    }
}

/// Backups older than this get an amber reminder.
const STALE_MS: i64 = 14 * 24 * 60 * 60 * 1000;

#[component]
pub fn DataTab() -> impl IntoView {
    let state = expect_context::<RwSignal<AppData>>();
    let Persisted(persisted) = expect_context::<Persisted>();
    let pending = RwSignal::new(None::<AppData>);
    let message = RwSignal::new(String::new());

    let export = move |_| match state.with_untracked(storage::download_backup) {
        Ok(()) => {
            state.update(|d| d.last_backup_ms = Some(now_ms()));
            message.set("Backup saved.".into());
        }
        Err(_) => message.set("Export failed.".into()),
    };
    let replace = move |_| {
        if let Some(mut data) = pending.get_untracked() {
            // Restoring is this phone's latest change, so its settings and
            // plan win over the cloud copy's.
            data.updated_ms = now_ms();
            state.set(data);
            message.set("Backup restored.".into());
        }
        pending.set(None);
    };

    view! {
        <section class="card">
            <h2 class="card-title">
                <Svg icon=Icon::Dumbbell />
                "Units"
            </h2>
            <UnitsPicker />
            <p class="muted">"Past weights stay the same, shown in the unit you pick."</p>
        </section>
        <CloudBackup />
        <crate::rest_alert::RestAlertsCard />
        <CoachNotes />
        <section class="card">
            <h2 class="card-title">
                <Svg icon=Icon::Download />
                "Backup file"
            </h2>
            <p>
                "A copy you keep yourself, for example in iCloud Drive. Worth having even with cloud backup, since phones can clear website data."
            </p>
            <p
                class="backup-status"
                class:stale=move || state.with(|d| d.last_backup_ms.is_none_or(|ms| now_ms() - ms > STALE_MS))
            >
                {move || {
                    state.with(|d| {
                        d.last_backup_ms
                            .map_or("No backup yet.".to_string(), |ms| format!("Last backup: {}", fmt_date(ms)))
                    })
                }}
            </p>
            <div class="row">
                <button class="primary" on:click=export>
                    <Svg icon=Icon::Download />
                    "Export backup"
                </button>
                <label class="button">
                    <Svg icon=Icon::Upload />
                    "Import backup"
                    <input
                        type="file"
                        accept="application/json,.json"
                        class="hidden-file"
                        on:change:target=move |ev| {
                            let input = ev.target();
                            let Some(file) = input.files().and_then(|files| files.get(0)) else { return };
                            input.set_value("");
                            leptos::task::spawn_local(async move {
                                match storage::read_backup(file).await {
                                    Ok(data) => pending.set(Some(data)),
                                    Err(err) => message.set(err),
                                }
                            });
                        }
                    />
                </label>
            </div>
            {move || {
                pending
                    .with(|p| p.as_ref().map(|data| data.logs.len()))
                    .map(|workouts| {
                        view! {
                            <div class="warn">
                                <p>
                                    {format!("Replace everything on this phone with this backup ({workouts} workouts)?")}
                                </p>
                                <div class="row">
                                    <button class="danger" on:click=replace>
                                        "Replace"
                                    </button>
                                    <button on:click=move |_| pending.set(None)>"Cancel"</button>
                                </div>
                            </div>
                        }
                    })
            }}
            <p class="msg">{move || message.get()}</p>
        </section>
        <section class="card">
            <h2 class="card-title">
                <Svg icon=Icon::Shield />
                "Storage"
            </h2>
            <p class="muted">
                {move || match persisted.get() {
                    Some(true) => "This browser marked your data as persistent.",
                    Some(false) => "This browser has not marked your data as persistent. Keep exporting backups.",
                    None => "Checking storage…",
                }}
            </p>
        </section>
        <Reset />
    }
}
