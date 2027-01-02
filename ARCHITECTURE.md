# Architecture

How Zero-One is put together, and the rules a change must not break. For setup and the pull request process, see [CONTRIBUTING.md](CONTRIBUTING.md).

## The parts

```
phone                                              your own Cloudflare Worker (optional)
┌──────────────────────────────────────┐           ┌─────────────────────────────┐
│ app/     screens, storage, sync      │  HTTPS    │ worker/  prompts, API key,  │
│   │ calls                            │ ────────▶ │          encrypted backup,  │
│ engine/  every training rule,        │           │          rest alerts        │
│          the coach's turn and tools  │           └──────────────┬──────────────┘
└──────────────────────────────────────┘                          ▼
                                                    AI model, push services
```

| Folder | What it holds |
|---|---|
| `engine/` | Pure Rust, with no browser or network code: the plan, the weights, volume, the log, stored data, merging and the coach agent |
| `app/` | The Leptos UI, compiled to WebAssembly. Small JavaScript files in `app/js/` cover what is easier outside Rust: encryption, notifications, sound and motion |
| `worker/` | A Cloudflare Worker: the coach's prompts and model calls, storage for the encrypted backup, and rest alerts |
| `contract/` | Requests and answers that both the engine's and the Worker's tests read, so the two stay in step |
| `eval/` | Runs the coach against the real model, and a log of the results |
| `e2e/` | Playwright browser tests |

## Rules a change must not break

### 1. Training logic lives in `engine`

The app shows what the engine returns and saves what the athlete does. It does not work out sets, reps, weights, rest or volume. That way every rule is tested with `cargo test`, without a browser.

### 2. The engine sets the numbers, never the AI

The coach explains the engine's numbers and can propose a change. The engine checks that change and builds the new sessions. Don't add a path where a model's output becomes a weight, a rep target or a set count.

### 3. Every training rule has a source

A new or changed rule needs a citation in the README's table and a reason the athlete can read in plain words. If a number is the app's own estimate, say so.

### 4. The app works offline and without the coach

Planning, logging, progression and progress must work with no signal and no Worker. Most people never set up the coach, so a feature can't depend on it unless it is part of the coach, cloud backup or rest alerts.

### 5. Plan changes proposed by the coach wait for Apply

The athlete sees what is different, taps Apply, and can undo it. The coach's own notes are the one thing it saves by itself. They stay visible and can be forgotten.

### 6. Old data always loads

People's training history lives only on their phone, in old copies and in backup files.

- A new stored field uses `#[serde(default)]`, and `skip_serializing_if` when it is empty.
- Don't rename or remove a stored field or enum value.
- `DATA_VERSION` stays the same. The app refuses a backup with any other version, so raising it needs a migration, agreed in an issue first.
- Prefer working a value out from the log over storing it.

Stored weights are always kilograms and stored lengths centimetres. `engine/src/units.rs` converts; only the rules, the screens and the coach's text use the athlete's unit.

### 7. Two phones still merge

`merge` in `engine/src/memory.rs` combines two copies of the data. Workouts, body entries, notes and chat are matched one by one. Settings, plan and the workout in progress come from the copy changed last. A new field in `AppData` needs a decision:

- If it is a list that both phones can add to, merge it entry by entry. Keep a marker for deleted entries, so merging doesn't bring them back.
- If the latest copy should win, add it to `changed_last_key` in `engine/src/data.rs`.

Add a merge test either way.

### 8. Data stays on the phone, and anything that leaves is stated

The app has no account, analytics or tracking of its own; demo videos load from YouTube when opened. The cloud backup is encrypted on the phone, and the Worker can't read it. A change that sends anything new off the phone, including to the coach's model, says so in the pull request and in the README.

### 9. The Worker holds the secrets

API keys and the access code are Worker secrets. They never go in the app, the repository, a log or a test fixture.

## Where to make a change

| To change | Start in |
|---|---|
| Exercises, form cues, demo videos | `engine/src/catalog.rs`, `cues.rs`, `demos.rs` |
| How the week is built | `engine/src/program.rs`, checked by `program/invariants.rs` |
| The next weight and reps | `engine/src/progression.rs` |
| Goals, and the card each shows on Progress | `engine/src/aim.rs`, `goal_card.rs` |
| Warm-ups and plates | `engine/src/warmup.rs`, `plates.rs` |
| Kilograms and pounds | `engine/src/units.rs` |
| Stored data and backup files | `engine/src/data.rs` |
| Merging two phones | `engine/src/memory.rs` |
| Changes the coach can propose | `engine/src/change.rs`, `review.rs` |
| The coach's turn, tools and checks | `engine/src/agent/` |
| The coach's prompts and tool schemas | `worker/src/agent.js` |
| A screen | `app/src/*_tab.rs`, with styles in `app/style.css` |
| Offline use and updates | `app/sw.js` |

Most files open with a comment that says what they do. The README explains [how the coach agent works](README.md#the-coach-agent) in detail.
