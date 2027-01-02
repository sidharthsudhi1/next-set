//! The contract between the engine and the Worker's `/agent` route, in
//! `contract/agent/`. The Worker's tests read the same files.

use engine::agent::Mode;
use engine::agent::turn::{Next, Step, Turn};
use engine::catalog::{Equipment, Joint, Muscle};
use engine::change::parse;
use engine::data::AppData;
use engine::memory::{ChatMessage, Speaker};
use engine::testkit::{NOW, athlete, date, week};
use serde_json::{Value, json};

const NAMES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../contract/agent/names.json");

/// The kinds of change and the goals `parse` reads, as the coach writes them.
const KINDS: [&str; 5] = ["week", "plan", "swap", "deload", "new block"];
const GOALS: [&str; 4] = ["muscle", "strength", "lose weight", "tone up"];

/// The names the Worker's `propose_change` schema may offer.
fn names() -> Value {
    json!({
        "tools": engine::agent::tools::NAMES,
        "kinds": KINDS,
        "goals": GOALS,
        "equipment": Equipment::ALL.map(Equipment::name),
        "muscles": Muscle::ALL.map(Muscle::name),
        "joints": Joint::ALL.map(Joint::name),
    })
}

#[test]
fn names_json_is_up_to_date() {
    let want = names();
    if std::env::var_os("UPDATE_CONTRACT").is_some() {
        std::fs::write(NAMES, serde_json::to_string_pretty(&want).unwrap() + "\n").unwrap();
    }
    let have: Value = std::fs::read_to_string(NAMES)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    assert_eq!(
        have, want,
        "contract/agent/names.json is out of date: rerun with UPDATE_CONTRACT=1"
    );
}

#[test]
fn every_name_in_the_contract_is_one_the_engine_reads() {
    for kind in KINDS {
        let read = parse(&json!({ "change": kind }).to_string());
        assert!(
            !read.as_ref().is_err_and(|e| e.contains("unknown kind")),
            "{kind}: {read:?}"
        );
    }
    for goal in GOALS {
        let read = parse(&json!({ "change": "plan", "goal": goal }).to_string());
        assert!(read.is_ok(), "{goal}: {read:?}");
    }
    let all = json!({
        "change": "plan",
        "equipment": Equipment::ALL.map(Equipment::name),
        "focus": Muscle::ALL.map(Muscle::name),
        "spare": Joint::ALL.map(Joint::name),
    });
    let read = parse(&all.to_string());
    assert!(read.is_ok(), "{read:?}");
}

const CONTRACT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../contract/agent");

fn fixture(dir: &str, name: &str) -> Value {
    let path = format!("{CONTRACT}/{dir}/{name}.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The engine's request must be contract/agent/requests/<name>.json, as
/// parsed JSON. The Worker's tests check that it accepts every one.
fn golden(name: &str, next: &Next) {
    let Next::Call(call) = next else {
        panic!("{name}: expected a call, got {next:?}");
    };
    let path = format!("{CONTRACT}/requests/{name}.json");
    if std::env::var_os("UPDATE_CONTRACT").is_some() {
        std::fs::write(
            &path,
            serde_json::to_string_pretty(&call.body).unwrap() + "\n",
        )
        .unwrap();
    }
    assert_eq!(
        fixture("requests", name),
        call.body,
        "contract/agent/requests/{name}.json is out of date: rerun with UPDATE_CONTRACT=1"
    );
}

const TWO_DAYS: &str = "I can only train two more days this week, Thursday and Saturday.";

/// The two-days scenario: routed to change, and propose_change called.
fn two_days(d: &AppData) -> (Turn, Next) {
    let (mut turn, _) = Turn::start(Mode::Chat, TWO_DAYS, d, NOW, week(), &date);
    turn.resume(d, NOW, week(), &date, Ok(fixture("responses", "route")));
    let next = turn.resume(
        d,
        NOW,
        week(),
        &date,
        Ok(fixture("responses", "act-tool-calls")),
    );
    (turn, next)
}

#[test]
fn the_engines_requests_are_the_contracts() {
    // A follow-up to a deload suggested in words.
    let mut d = athlete(3, 1);
    for (id, from, text) in [
        (
            "a1",
            Speaker::Athlete,
            "I feel beaten up and my sleep is bad this week.",
        ),
        (
            "c1",
            Speaker::Coach,
            "Feeling beaten up and sleeping badly are signs that fatigue is building. Taking the deload now would help you recover. Do you want me to make this week the deload week?",
        ),
    ] {
        d.coach.add_message(ChatMessage {
            id: id.into(),
            at_ms: 0,
            from,
            text: text.into(),
        });
    }
    let (_, next) = Turn::start(Mode::Chat, "Yes, do that.", &d, NOW, week(), &date);
    golden("route", &next);

    let d = athlete(3, 1);
    let (mut turn, next) = Turn::start(Mode::Chat, TWO_DAYS, &d, NOW, week(), &date);
    assert!(matches!(&next, Next::Call(c) if c.step == Step::Route));
    let next = turn.resume(&d, NOW, week(), &date, Ok(fixture("responses", "route")));
    golden("act-first", &next);
    let next = turn.resume(
        &d,
        NOW,
        week(),
        &date,
        Ok(fixture("responses", "act-tool-calls")),
    );
    golden("act-tool-results", &next);
    let promise = json!({ "content": "Two days works. Keep Lower A and Upper B for Thursday and Saturday, and skip Lower B this week.", "tool_calls": [] });
    let next = turn.resume(&d, NOW, week(), &date, Ok(promise));
    golden("act-revise", &next);
    let act_text = fixture("responses", "act-text");
    let next = turn.resume(&d, NOW, week(), &date, Ok(act_text.clone()));
    golden("check", &next);
    let Next::Done(o) = turn.resume(
        &d,
        NOW,
        week(),
        &date,
        Ok(fixture("responses", "check-pass")),
    ) else {
        panic!("expected the turn to be done");
    };
    assert_eq!(o.reply, act_text["content"].as_str().unwrap());

    // Three rounds with tools leave the fourth without.
    let (mut turn, _) = two_days(&d);
    let mut next = Next::Failed {
        error: String::new(),
        trace: Vec::new(),
    };
    for (i, (name, args)) in [
        ("week_status", "{}"),
        ("exercise_history", r#"{"exercise":"Back Squat","last":2}"#),
    ]
    .into_iter()
    .enumerate()
    {
        let calls = json!({ "content": "", "tool_calls": [{ "id": format!("call_{}", i + 2), "type": "function", "function": { "name": name, "arguments": args } }] });
        next = turn.resume(&d, NOW, week(), &date, Ok(calls));
    }
    golden("act-final", &next);
}

#[test]
fn every_worker_response_in_the_contract_drives_a_turn() {
    let d = athlete(3, 1);
    let (mut turn, _) = Turn::start(Mode::Chat, TWO_DAYS, &d, NOW, week(), &date);
    let next = turn.resume(
        &d,
        NOW,
        week(),
        &date,
        Ok(fixture("responses", "route-invalid")),
    );
    assert!(
        matches!(&next, Next::Call(c) if c.body["intent"] == "change"),
        "{next:?}"
    );

    for (verdict, revised) in [
        ("check-pass", false),
        ("check-invalid", false),
        ("check-revise", true),
    ] {
        let (mut turn, _) = two_days(&d);
        turn.resume(&d, NOW, week(), &date, Ok(fixture("responses", "act-text")));
        let next = turn.resume(&d, NOW, week(), &date, Ok(fixture("responses", verdict)));
        match next {
            Next::Call(c) if revised => {
                let problem = c.body["revise"][0].as_str().unwrap();
                assert!(
                    problem.starts_with("R1: \"Keep Lower A and Upper B"),
                    "{problem}"
                );
            }
            Next::Done(o) if !revised => assert_eq!(o.degraded, None, "{verdict}"),
            other => panic!("{verdict}: {other:?}"),
        }
    }
}
