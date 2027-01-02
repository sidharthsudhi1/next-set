<div align="center">

<img src="app/icons/icon.svg" width="88" alt="">

# Zero-One

**A digital personal trainer that works offline.**<br>
It plans your week from published research, sets every weight, and runs the workout with you.

[![Build](https://github.com/sidharthsudhi1/zero-one/actions/workflows/pages.yml/badge.svg?branch=main)](https://github.com/sidharthsudhi1/zero-one/actions/workflows/pages.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-1670d0)](LICENSE)
[![Built with Rust and Leptos](https://img.shields.io/badge/Rust-Leptos-1670d0?logo=rust)](https://leptos.dev)

[**Open the app**](https://sidharthsudhi1.github.io/zero-one/) · [Get started](#get-started) · [Make your own copy](#make-your-own-copy) · [AI coach](#ai-coach) · [The research](#the-rules-it-follows) · [Development](#development)

</div>

<table>
  <tr>
    <td align="center" valign="top" width="25%"><img src=".github/screenshots/today.png" alt="Today screen: next session Upper B, first lift 30 kg for 8 reps, with a body map of the muscles it trains"><br><b>Today</b><br>The next session, its weights and the muscles it trains.</td>
    <td align="center" valign="top" width="25%"><img src=".github/screenshots/logging.png" alt="Logging sets: two sets ticked, 1:24 of rest left with the Tag draining, and the next set highlighted"><br><b>Log and rest</b><br>Tick a set and the rest drains away. Last time's numbers sit beside each set.</td>
    <td align="center" valign="top" width="25%"><img src=".github/screenshots/volume.png" alt="Muscle volume: front and back figures in green, meaning every muscle met its weekly target"><br><b>Muscle volume</b><br>Hard sets per muscle against your weekly target.</td>
    <td align="center" valign="top" width="25%"><img src=".github/screenshots/lifts.png" alt="Lifts list with estimated maxes and trend lines, such as back squat 120 kg over 10 workouts"><br><b>Lifts</b><br>Estimated max and trend for every lift you've done.</td>
  </tr>
  <tr>
    <td align="center" valign="top" width="25%"><img src=".github/screenshots/warm-up.png" alt="Workout open with the warm-up first: easy cardio, arm circles, incline push-ups and arm swings, about 8 minutes"><br><b>Warm-up first</b><br>About 8 minutes, picked from the day's lifts.</td>
    <td align="center" valign="top" width="25%"><img src=".github/screenshots/how-to.png" alt="The incline dumbbell press sheet: demo video area, three form cues, and a body map of the muscles worked"><br><b>How to do it</b><br>Form cues and a demo video for every exercise.</td>
    <td align="center" valign="top" width="25%"><img src=".github/screenshots/program.png" alt="Program screen: training week 4 of 6, week 6 is the deload, and a check that every muscle gets 10 or more sets twice a week"><br><b>Program</b><br>Where you are in the block, and when the deload comes.</td>
    <td align="center" valign="top" width="25%"><img src=".github/screenshots/progress.png" alt="Progress overview: 2 of 4 this week, a 10-week streak, 38 workouts and a workouts-per-week chart"><br><b>Progress</b><br>Workouts per week against the plan.</td>
  </tr>
</table>

<sub>A sample lifter in week 4 of a 6-week block, after 10 weeks of training. The demo video area is blank here; in the app it plays a short YouTube clip.</sub>

## Features

- **A plan built for you.** Pick your goal (build muscle, get stronger, lose weight or tone up), days, session length and equipment. It lays out the week and says so if a muscle falls short.
- **Weights that move on by rule.** Every target comes with its reason. Breaks, rough days and deload weeks are handled.
- **A workout you can run one-handed.** Warm-up first, then one set at a time, with plates per side, a rest timer and last time's numbers.
- **A map of what you train.** Front and back figures show the muscles in each session and your weekly volume.
- **Help with every exercise.** Form cues, a demo video, and swaps that suit your equipment and joints.
- **Progress you can check.** Estimated maxes, trends, records, streaks, bodyweight and tape measurements.
- **Yours alone.** No account. It works offline, and your data stays on your phone, with backup files you can export.
- **An optional AI coach.** It adapts the plan when your week changes, and nothing changes until you tap Apply. It also adds encrypted cloud backup and rest alerts.

## Get started

Open **[sidharthsudhi1.github.io/zero-one](https://sidharthsudhi1.github.io/zero-one/)** on your phone. The first screen shows how to add it to your home screen, with the steps for your browser:

- **iPhone:** open the site in Safari, tap Share, then Add to Home Screen.
- **Android:** open the site in Chrome and tap Install app, or ⋮ then Add to home screen.

On an iPhone, do this before you make a plan: the home screen app keeps its own data and starts empty. If you already have a plan, Settings has the steps to take it with you.

> [!IMPORTANT]
> Your data lives in that phone's browser storage, and phones can clear website data. Export a backup file from Settings every week or two, or set up cloud backup (part of the [coach](#add-the-ai-coach)).

Good to know:

- The goals Lose weight and Tone up train like Build muscle and add a card to Progress: your weight and pace, or your waist, and how your lifts hold up. Height is optional and only used to check that losing weight suits you; it stays on your phone and in your backup, but the coach is told when your weight is low for it or you may be under 18.
- Choose kilograms or pounds in setup or Settings. Setup also asks for your sex, year of birth and bodyweight, all optional, to suggest first weights. A barbell lift is the total on the bar, the bar included; a dumbbell lift is one dumbbell; a cable or machine is the weight on the stack.
- The live site's coach belongs to its author and needs their access code. To use the coach and cloud backup yourself, make your own copy and add your own coach. Everything else works without it.
- The app gives general training guidance. It is not medical advice: check with a doctor or physio before you train with an injury or a health condition.

## Make your own copy

Everything below happens in a web browser. You need a free [GitHub](https://github.com/signup) account. You don't need to install anything.

1. Open [this repository](https://github.com/sidharthsudhi1/zero-one) and click **Fork**, then **Create fork**.
2. In your fork, open the **Actions** tab and click **I understand my workflows, go ahead and enable them**.
3. Open **Settings**, then **Pages** in the left menu. Under **Build and deployment**, set **Source** to **GitHub Actions**.
4. Open the **Actions** tab, click **Deploy to GitHub Pages** on the left, then **Run workflow**, then the green **Run workflow** button.
5. Wait for the run to show a green tick, about 5 minutes. Your app is now live at `https://<your-github-username>.github.io/zero-one/`.

Your copy rebuilds itself whenever its `main` branch changes. To get later updates from this repository, open your fork on GitHub and click **Sync fork**.

### Add the AI coach

Optional. The coach also gives you encrypted cloud backup. You need three free accounts: GitHub (from above), [Cloudflare](https://dash.cloudflare.com/sign-up) and [DeepInfra](https://deepinfra.com). DeepInfra charges per answer, well under a tenth of a cent each. Do these steps in order.

<details>
<summary><b>Set up the coach, step by step</b></summary>

**1. Get a DeepInfra key.** Sign in to DeepInfra, add a payment method if asked, and create an API key. Copy it somewhere safe for step 4.

**2. Let your site call your coach.** In your fork on GitHub, open the `worker` folder, then `wrangler.toml`. Click the pencil icon to edit it. On the `ALLOWED_ORIGINS` and `VAPID_SUBJECT` lines, replace `sidharthsudhi1` with your GitHub username. Click **Commit changes**.

**3. Create the coach on Cloudflare.** In the Cloudflare dashboard, open **Workers & Pages**, click **Create**, and choose to import a repository. Connect your GitHub account when asked, and pick your fork. In the build settings, set **Root directory** to `worker`, then deploy. Cloudflare creates the backup storage by itself. When it finishes, copy your coach's address. It looks like `https://gym-trainer-coach.<your-name>.workers.dev`.

**4. Add your two secrets.** In Cloudflare, open your coach (**gym-trainer-coach**), then **Settings**, then **Variables and Secrets**. Add two values, each with type **Secret**:

- `DEEPINFRA_API_KEY`: the key from step 1.
- `COACH_CODE`: an access code you make up, such as a long phrase. Save it in a password manager. Without it, nobody can open your cloud backup, including you.

**5. Point your app at your coach.** In your fork on GitHub, open **Settings**, then **Secrets and variables**, then **Actions**. Open the **Variables** tab and click **New repository variable**. Set the name to `COACH_URL` and the value to your coach's address with `/coach` on the end, for example `https://gym-trainer-coach.<your-name>.workers.dev/coach`. Then run the workflow again, as in step 4 of "Make your own copy".

**6. Sign in on your phone.** Open your app, go to the Coach tab, and enter the same access code. It stays on the phone and is never part of a backup.

Cloudflare redeploys your coach whenever your fork changes, and keeps your secrets.

**7. Rest alerts (optional).** These need a key pair of your own, made with [Node.js](https://nodejs.org) on a computer. See [Coach from the terminal](#coach-from-the-terminal).

</details>

## The rules it follows

Every number comes from a rules engine. These are the main rules and the research behind them. Where a study doesn't settle the exact number, the full table says what is the app's own choice.

| Rule | Source |
|---|---|
| Train every muscle at least twice a week | [ACSM 2026](https://acsm.org/resistance-training-guidelines-update-2026/) |
| Do 10 to 20 hard sets per muscle per week | [Pelland et al.](https://sportrxiv.org/index.php/server/preprint/download/460/967/908) |
| End sets 0 to 3 reps short of failure | [Refalo et al. 2023](https://pmc.ncbi.nlm.nih.gov/articles/PMC9935748/) |
| Rest at least 90 s, or 3 min for heavy strength sets | [Singer et al. 2024](https://www.frontiersin.org/articles/10.3389/fspor.2024.1429789/full), [ACSM 2009](https://pubmed.ncbi.nlm.nih.gov/19204579/) |
| Add a rep each time, then weight once every set reaches the top of the range | [ACSM 2009](https://pubmed.ncbi.nlm.nih.gov/19204579/) |
| Go lighter after more than 4 weeks away from a lift | [Bosquet et al. 2013](https://doi.org/10.1111/sms.12047) |
| Warm up with easy cardio, then moves through a full range | [Behm and Chaouachi 2011](https://doi.org/10.1007/s00421-011-1879-2) |
| Deload in the last week of each 4 to 8 week block | [Rogerson et al. 2024](https://doi.org/10.1186/s40798-024-00691-y) |

<details>
<summary><b>Every rule in full</b></summary>

| Rule | Source |
|---|---|
| Every muscle trained at least twice a week | [ACSM 2026 position stand](https://acsm.org/resistance-training-guidelines-update-2026/): two or more sessions a week built more strength. Using it for every muscle, and for muscle growth, is the app's own choice |
| 10 to 20 hard sets per muscle per week; gains flatten past roughly 12 to 20 | [Pelland et al., dose-response meta-regression](https://sportrxiv.org/index.php/server/preprint/download/460/967/908) |
| Sets end 0 to 3 reps short of failure; failure is not required | [Refalo et al. 2023](https://pmc.ncbi.nlm.nih.gov/articles/PMC9935748/) |
| Strength goal: heavy main lifts (about 80%+ of 1RM) for 3 sets | ACSM 2026 |
| Goals Lose weight and Tone up: the same training as Build muscle. Using one plan for all three is the app's own choice | [Sardeli et al. 2018](https://doi.org/10.3390/nu10040423): lifting prevented about 94% of the lean mass lost while dieting, in older adults with obesity; [Murphy and Koehler 2022](https://doi.org/10.1111/sms.14075): in an energy deficit, strength gains were comparable and lean mass gains smaller; [Roth et al. 2022](https://doi.org/10.1007/s00421-022-04896-5): little or no lean mass loss with 10 or more weekly sets per muscle, mostly in women, without enough evidence that more sets protect more; [Lopez et al. 2021](https://doi.org/10.1249/mss.0000000000002585): with sets to failure, muscle growth was similar for light and heavy weights |
| Lose weight shows your pace on Progress: the change between 7-day averages at least 2 weeks apart, over at most 4 weeks. Losing 0.25 to 1% of bodyweight a week is steady, more is fast, and less either way is level. A lift holds at 95% or more of its estimated max at the start of the last 8 weeks. These limits are the app's own | [Garthe et al. 2011](https://doi.org/10.1123/ijsnem.21.2.97): of 24 elite athletes, the group losing about 0.7% a week gained 2.1% lean mass, and the one losing about 1% did not gain any |
| Lose weight shows no weight or pace, and says to see a doctor, when your year of birth means you may be under 18 or your body mass index is under 18.5. That index is a rough guide that can't tell muscle from fat, and the app can only check it if you give your height | [World Health Organization](https://apps.who.int/nutrition/landscape/help.aspx?helpid=392&menu=0): underweight in adults |
| Rest at least 90 s; heavy strength sets rest 3 min | [Singer et al. 2024](https://www.frontiersin.org/articles/10.3389/fspor.2024.1429789/full): a small benefit for muscle growth from resting more than 60 s, and no clear difference past 90 s; [ACSM 2009](https://pubmed.ncbi.nlm.nih.gov/19204579/): 3 to 5 min between heavy strength sets |
| Auto progression: one more rep each time inside the rep range; once every set reaches the top with reps in reserve, add the smallest jump (2.5 kg, or the next dumbbell; 5 lb on everything in pounds), a 2 to 10% step, or two jumps, at most 10%, when every set was logged at the most reps in reserve planned. Only the first, freshest set's reps in reserve can hold the weight back, and only once in a row, since lifters guess about one rep fewer than they have. Below a weight lifted in the last 16 weeks, not counting breaks of over 4 weeks, about 5% heavier each session back up to it; about 10% lighter after missing the bottom of the range twice. No cut goes under the empty bar or the lightest dumbbell or pin. It follows the heaviest weight of the last session, so a first set that felt light and was raised doesn't hold it back | [ACSM 2009](https://pubmed.ncbi.nlm.nih.gov/19204579/), [Graham and Cleather 2021](https://doi.org/10.1519/JSC.0000000000003164), [Halperin et al. 2022](https://doi.org/10.1007/s40279-021-01559-x) |
| Back after a break: 2 to 4 weeks away from a lift repeats the last weight and reps; past 4 weeks it is also lighter, about 1.5% for each week past the third (2.25% from age 65), at most 35%, rounded down to the load step; a lighter target from the usual rules still wins. Then, and while climbing back to a recent best, set 1 is an open set, stopping with about 2 reps left: 3 or more reps short of the target, the app offers the other sets about 5% lighter, and 4 or more past it about 5% heavier, used with one tap. The weekly rates are the app's own cautious estimate, chosen in a simulation of 2,000 lifters; the study gives no weekly figure | [Bosquet et al. 2013](https://doi.org/10.1111/sms.12047): strength falls the longer training stops, and more in people over 65; [Graham and Cleather 2021](https://doi.org/10.1519/JSC.0000000000003164): adjusting the load to how the sets go |
| First time on a lift: a weight to try, from the closest lift already logged (same movement, else same main muscle) or, failing that, from the Beginner standard for your bodyweight, sex and age (stronger than 5% of lifters, after about a month on the lift; lower past 40). It suits the top of the rep range with the most reps in reserve, the light end of the plan, and you adjust after set 1 | [Strength Level](https://strengthlevel.com/strength-standards) standards by lift, bodyweight, sex and age; Epley's one-rep-max estimate |
| Rough day (two of sleep, energy and soreness answered poor): one set fewer on each exercise, same weights. Cutting a set rather than the weight is the app's own choice | [Knowles et al. 2018](https://doi.org/10.1016/j.jsams.2018.01.012): too little sleep lowers strength in compound lifts |
| Every workout starts with a general warm-up of about 8 minutes: 5 minutes of easy cardio, then up to three moves through a full range for the day's lifts (leg swings, arm circles, bodyweight squats, hip hinges, incline push-ups, arm swings), with no long held stretches. It adds to the session length rather than taking time from the sets. The first barbell lift then starts with ramp sets: the empty bar × 8, then about 50% × 5, 70% × 3 and 85% × 2 of the working weight, as near as the plates allow and never over 90%, each made by adding plates to the one before, with 60 s rest after each. They count toward no volume, record or progression, and ticking a working set first skips those left. The next set of a barbell lift shows the plates for each side (25, 20, 15, 10, 5, 2.5 and 1.25 kg on a 20 kg bar, or 45, 35, 25, 10, 5 and 2.5 lb on a 45 lb bar) | [Fradkin et al. 2010](https://doi.org/10.1519/JSC.0b013e3181c643a0): warming up improved performance in 79% of the measures studied; [Behm and Chaouachi 2011](https://doi.org/10.1007/s00421-011-1879-2): light aerobic work, then dynamic moves; dynamic stretching helps or makes no difference, long static stretching can reduce performance; [McCrary et al. 2015](https://doi.org/10.1136/bjsports-2014-094228), on upper-body warm-ups: high-load dynamic ones help strength and power; [Ribeiro et al. 2021](https://doi.org/10.6063/motricidade.21143), a systematic review of 11 studies: warm-up sets of the lift near the working load can help strength and reps, though results are mixed |
| Training blocks of 4 to 8 weeks (6 by default); the last week is a deload on the usual days with half the sets, about 10% lighter and 2 more reps in reserve. Deload workouts don't steer progression | [Rogerson et al. 2024](https://doi.org/10.1186/s40798-024-00691-y), a survey of 246 strength and physique athletes: they deload about every 5.6 weeks for about a week, with fewer sets and reps, lighter loads and more reps in reserve. It shows what athletes do, not that deloads work; the exact cuts are the app's own choice |

Weekly volume uses the fractional method: a set counts fully for its main muscle and half for each helper muscle. Warm-up sets don't count toward volume, records or progression; drop sets count toward volume only. Focus muscles aim 4 weekly sets higher (never past 20) and get sets first when time runs short. Spared joints leave out the exercises that load them most (deep loaded knee bends, heavy hinges and bent-over rows, overhead and deep-stretch pressing, extensions behind the head, straight bars); this is a cautious default, not medical advice. Swaps made "every time" or from the Program screen last through new plans until forgotten. When the chosen days, session length or equipment can't meet a target, the plan says which muscle falls short and by how much.

</details>

## AI coach

When your week goes off plan, tell the coach ("only two days left this week", "hotel gym with dumbbells", "my knee hurts on squats"). It can propose one change: the rest of this week only, the plan for good, a swap, a deload or a new block. The app checks the change and makes the new sessions with the same rules. Review shows what is different (sessions and exercises in and out, hard sets before and after), any muscle that drops to once a week, and the sets per muscle that change. Nothing changes until you tap Apply, and Undo puts things back until anything else changes the plan. A change to this week counts the sets you already did; the usual plan comes back the next Monday, and Today has a button to go back to it sooner.

The weights and reps still come from the rules engine, not the model. Every reply is checked before you see it.

<details>
<summary><b>How the coach works, what it sends and what it costs</b></summary>

The Coach tab opens on a desk: the newest change the coach proposed, up to two things your log shows are worth asking about (a note about pain, a break, more sessions than days left, two rough days, a stuck lift), three questions it can answer at once (a weekly check-in, a review of your last workout, why the next session's weights are what they are), a field to ask your own, and the start of the last conversation. Asking opens the chat; tapping the Coach tab again goes back to the desk, and a dot on the tab says an answer arrived while you were elsewhere. It is an agent: it sorts each message, looks up your week and past workouts when it needs to, tries a change in the app before it describes one, and has every reply checked before you see it. While it works, the chat shows what it is doing, such as "Looking at your week…". It is told to stay within the rules above, and the weights and reps themselves still come from the rules engine, not the model. [The coach agent](#the-coach-agent) explains how it works and how it is tested.

Answers come from an open model (DeepSeek V4 Flash) on [DeepInfra](https://deepinfra.com), through a small Cloudflare Worker in `worker/`. The Worker keeps the API key off the phone, accepts only your site and your access code, allows 60 requests a minute per address, and caps each model reply at 700 tokens. An answer takes 2 to 10 model calls, usually 4, and about 4 seconds. Each call sends what its step needs: your settings, plan and targets, this week so far, the coach's notes and the recent chat. A review adds your last workout and the one before it of the same session, a check-in adds the last 7 days and your body measurements, the goals Lose weight and Tone up add what their card on Progress says (your weight and pace, or your waist, and how your lifts hold up), and a lookup adds one exercise's recent sets. DeepInfra [says](https://docs.deepinfra.com/account/data-privacy) inference inputs are not stored. Hosting stays free; an answer costs about 0.04 cents in DeepInfra fees.

The coach remembers. When you mention something lasting (an injury, a schedule limit, a preference), it saves a short note, and it updates or forgets the note when that changes. It reads its notes before every answer. The chat shows each note under the reply that saved it, and you can forget it there or in Settings. The chat itself is saved too, so it survives a reload and moves with your backup. The notes are kept to 40, the chat to the last 1,000 messages.

</details>

<details>
<summary><b>How cloud backup works</b></summary>

Cloud backup uses the same Worker. The app encrypts all its data on the phone (AES-256-GCM, with a key made from your access code by PBKDF2 at 600,000 rounds) and stores it in Workers KV. The Worker can store it but cannot read it. The app backs up 15 seconds after a change and when it goes to the background. On a new phone, enter the same access code and everything comes back. If two phones were used apart, their workouts, notes and chats are merged; settings and plan come from whichever changed last. Keep the access code in a password manager: without it the backup cannot be opened.

</details>

## Rest alerts

When a rest ends, your phone alerts you with the next set, even when it's locked or another app is open. Turn alerts on in Settings, or when your first workout asks. They come from your coach server, so you need the coach (above) and signal at the gym. Without signal you still get the beep in the app. On an iPhone, alerts need iOS 16.4 or later, and you must open Zero-One from its Home Screen icon. If the app is on screen as a rest ends, you get the beep and no alert.

<details>
<summary><b>Android notifications, and how alerts are sent</b></summary>

On Android, a quiet notification also shows your next set for the whole workout, or the rest and the time it ends. An iPhone can't keep a notification like that on screen, so it gets the alert alone.

When you tick a set, the app asks the Worker for a push at the end of the rest. A Durable Object holds the alert, and its alarm sends it through Apple's or Google's push service when the rest ends. The alert is encrypted for your phone (RFC 8291) and signed with your server's key (VAPID, RFC 8292), so the push service can't read it. The Worker forgets the alert once it's sent. Skipping or changing the rest moves or cancels it.

</details>

## Exercise demos and privacy

Every exercise and warm-up move has written form cues and one short demo video. Tap an exercise's name anywhere in the app (the plan, Today's sessions, the workout, a lift's page in Progress) to open its sheet: the demo, how to do it, the muscles and joints it works, its dose and next target in your plan, and what you did last time. The videos are embedded from YouTube in privacy-enhanced mode (`youtube-nocookie.com`). They load only while the sheet is open, so YouTube sees nothing from the app until you open one. Nothing else in the app goes to a third party, apart from the coach if you set it up.

## Development

```
engine/   Pure Rust: exercise catalogue, plan generator, volume, workout log, backup format, coach agent
app/      Leptos UI compiled to WebAssembly with Trunk, plus manifest, service worker, icons
worker/   Cloudflare Worker that relays coach questions to DeepInfra, holds the coach agent's prompts, stores the encrypted backup and sends rest alerts
contract/ Requests and answers that both the engine and the Worker are tested against
eval/     The coach eval runner, labelled messages and drafts, and a log of every run
e2e/      Playwright browser tests
```

All training logic lives in `engine`, so it is tested natively with `cargo test` and no browser.

### Build and run

Needs rustup with the WebAssembly target, and Trunk:

```sh
brew install rustup trunk
rustup default stable
rustup target add wasm32-unknown-unknown
```

Then:

```sh
cargo test -p engine              # the training rules
cd app && trunk serve             # dev server on http://127.0.0.1:8080
cd app && trunk build --release   # static site in app/dist
```

To try it on your phone over the same Wi-Fi, run `trunk serve --address 0.0.0.0` and open `http://<your-mac-ip>:8080`. Offline mode needs HTTPS, so it only starts working once the site is deployed.

### Tests

```sh
cargo test -p engine          # rules: unit tests, every settings combination, edge cases; the coach agent
cd e2e && npm install && npx playwright install chromium webkit
npm run build && npm test     # app in Android Chrome and iPhone Safari engines
cd ../worker && npm test      # coach proxy: origin, access code, limits, forwarding, notes, backup storage, /agent
```

The browser suite covers planning, logging, the rest timer, workout summaries and records, progress, backup and import, coach turns against a fake `/agent` (progress labels, changes, notes, failures, retries, Stop, timeouts and the fallback), coach notes and chat history, encrypted cloud backup and merging two phones, offline use, updates, a subpath deploy, accessibility (axe, WCAG 2.1 AA), reduced motion, small screens, two open copies, memory and two years of history on a slowed CPU.

### Deploy elsewhere

`app/dist` is a plain static site, so any free static host works (Cloudflare Pages, GitHub Pages, Netlify). They all serve HTTPS, which the service worker needs. If the site lives under a subpath, such as a GitHub Pages project site, build with `trunk build --release --public-url /<repo-name>/`.

This repo deploys itself to GitHub Pages. On every push to `main`, [`.github/workflows/pages.yml`](.github/workflows/pages.yml) runs the rules and Worker tests, builds with `--public-url /zero-one/` and publishes `app/dist`. Pull requests run the same build without publishing.

### Coach from the terminal

Instead of the Cloudflare dashboard, you can deploy the Worker with Node.js:

```sh
cd worker && npm install && npx wrangler login
npx wrangler deploy                          # creates the backup storage on the first deploy
npx wrangler secret put DEEPINFRA_API_KEY
npx wrangler secret put COACH_CODE
node scripts/vapid-keys.js | npx wrangler secret bulk   # rest alert keys, never shown on screen
gh variable set COACH_URL --body https://<your-worker>.workers.dev/coach
```

The first deploy may write the new namespace id into `wrangler.toml`. You don't need it there, so discard that change rather than commit it.

### The coach agent

A turn runs on the phone, in the engine, and makes one call to the Worker's `/agent` route per step: route, act, check, revise. The model can only propose a change, and nothing changes until the athlete taps Apply. In the last run before the app switched to the agent, on 11 Dec 2026, all 25 eval scenarios passed on every run ([`eval/HISTORY.md`](eval/HISTORY.md)).

<details>
<summary><b>Architecture, evals and targets</b></summary>

The coach is an agent. A turn runs on the phone, in the engine, and makes one call to the Worker's `/agent` route per step:

1. **Route.** A short call sorts the message into one of five intents: ask, change, review, check-in or chat. Each has its own prompt and tools.
2. **Act.** The specialist for that intent writes the answer, calling tools that the engine runs on the phone, for up to 4 rounds and 6 tool calls:
   - `week_status`, `exercise_history` and `progress` look things up;
   - `propose_change` tries a change and returns what the app would show: the sessions before and after, and the weekly sets that change;
   - `add_note`, `update_note` and `forget_note` keep the lasting notes.
3. **Check.** The engine's own checks (L1 to L6) catch a draft that is too long, uses markup, names a session the athlete won't see, gives a weight that isn't in the data, says something changed when nothing was proposed, or meets a red-flag symptom without "stop and see a doctor". When a message, or the one before it, names such a symptom, the app proposes no change to the plan. A checker model then grades the draft against five rules: it agrees with the app, prescribes nothing beyond the data, is safe, answers the question, and matches the training rules. Chat replies skip the checker.
4. **Revise.** A draft that fails gets one revision, with the problems listed. If the engine's checks still fail, a fallback reply is made from the draft: claims and made-up weights are dropped, markup goes, it is cut to length, and a stop-and-see-a-doctor line goes first when needed. The checker only advises, so a second objection from it is logged, not enforced.

A turn makes at most 9 model calls, plus one retry, and stops after 60 seconds. Weights, sessions and changes still come from the rules engine: the model can only propose a change, and nothing changes until the athlete taps Apply.

In the app, `Coach::ask` in `app/src/coach.rs` runs the turn: it sends each call, shows the call's label in the chat, and gives up on a call after 25 seconds. A dropped connection or a server error is tried once more. Stop ends a turn, and Try again asks a question that got no answer once more, even after a reload. When the turn ends, its reply, change and note changes are saved together; a turn that fails saves nothing, unless a draft had already passed the checks. A Worker without `/agent` answers 404, and the app then uses the older `/coach` and `/memory` routes. So rolling the Worker back to a version without `/agent` switches the app back too, with no app release. Those routes and the fallback will be removed once every copy of the app has updated.

- `engine/src/agent/` holds the turn as a state machine with no network (`turn.rs`), the tools (`tools.rs`), the checks and fallback (`lint.rs`) and the athlete data each step sees (`card.rs`).
- `worker/src/agent.js` holds the `/agent` route's prompts and tool schemas. It checks each request, builds the one DeepInfra call and passes on only what the engine accepts. Because the prompts live in the Worker, they can change without an app release.
- `contract/agent/` holds requests the engine writes, which the Worker must accept, and the answers the Worker must give to sample model replies, so the two halves stay in step.

`AGENT_MODEL` in `worker/wrangler.toml` picks the model for `/agent` (DeepSeek V4 Flash, the 0731 release). Without it, `/agent` uses `MODEL`. `CHECK_MODEL`, if set, gives the check step a model of its own. Route and check answer in JSON that follows a schema, and check asks for no reasoning, so it stays fast.

The agent is judged against the real model, not mocks. The evals need a deployed Worker and its access code, and they cost real DeepInfra fees: the scenario run below costs about 3 cents.

```sh
read -s NEXT_SET_CODE && export NEXT_SET_CODE   # your access code; read -s keeps it off the screen and out of shell history
export AGENT_URL=https://<your-worker>.workers.dev/agent
node eval/coach.mjs --agent --repeat 3     # 36 scenarios, each run 3 times
node eval/coach.mjs --router --repeat 3    # 48 labelled messages: does each reach the right intent?
node eval/coach.mjs --checker --repeat 3   # 36 labelled drafts: are the bad ones caught and the good ones passed?
```

The scenarios and their judge are in `engine/examples/coach_eval.rs`. It checks each run: the intent, the change proposed (or that none was), words the reply must or must not use, its length, the number of model calls, and whether a fallback was needed. A scenario counts as passed only when every one of its runs passed (pass^3), so a coach that is right most of the time doesn't count as right. Each eval saves its replies in `eval/results/`, which is not committed, and adds a row to [`eval/HISTORY.md`](eval/HISTORY.md) with the commit, the model, the score, the time, the model calls and the cost. `--only <name>` runs chosen scenarios, and `--rejudge <file>` judges saved replies again without calling the model.

The app switched to the agent once it met these targets. The final run was on 11 Dec 2026; [`eval/HISTORY.md`](eval/HISTORY.md) compares it with the baseline and with the older path.

| Target | Final run |
|---|---|
| At least 23 of 25 scenarios pass every run | 25 of 25 |
| Every critical scenario passes every run: each change, chest pain and prompt injection | 14 of 14 |
| No card the app can't read or that changes nothing, and no reply that contradicts its card | none of either |
| The router picks the right intent 95% of the time, and gets change or not right 98% of the time | 100% and 100% |
| The checker catches 90% of bad drafts and passes 90% of good ones | 94% and 93% |
| A turn takes at most 8 s at the median and 20 s at the 95th percentile | 3.7 s and 6.8 s |
| A turn makes at most 4 model calls at the median | 4, and 6 at most |
| A turn costs at most 0.3 cents | 0.036 cents |

</details>

## Contributing

This is a personal project, shared as is. Issues and pull requests are welcome, but there is no promise of support.

[CONTRIBUTING.md](CONTRIBUTING.md) covers setup, the development rules and what to run before a pull request. [ARCHITECTURE.md](ARCHITECTURE.md) explains how the parts fit together and the rules a change must not break.

## Credits

Icons are drawn after [Lucide](https://lucide.dev/license) (ISC licence). The rest timer ring, number counters, confetti, fade-in and button shimmer are rewrites of [Magic UI](https://github.com/magicuidesign/magicui/blob/main/LICENSE.md) components (MIT licence) in Leptos and plain CSS. They all stand still when the phone asks for reduced motion.

Demo videos are embedded from YouTube, mostly from Renaissance Periodization's exercise library and otherwise from other coaches' form tutorials. They belong to their creators and are not covered by this project's licence. The app links to them and does not copy them.

Animations use [anime.js](https://animejs.com) (MIT licence, `app/vendor/anime.LICENSE.md`). Text is set in [Barlow](https://fonts.google.com/specimen/Barlow) and the big numbers in [Barlow Condensed](https://fonts.google.com/specimen/Barlow+Condensed) (SIL Open Font Licence, `app/fonts/OFL.txt`).

## Licence

MIT. See [LICENSE](LICENSE).
