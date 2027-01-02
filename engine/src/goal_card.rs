//! What Progress shows for the goals that train like Build muscle: bodyweight
//! and its pace, or the waist, and how the lifts hold up. The coach reads the
//! same words. The limits below are the app's own choices unless they name a
//! source.

use crate::aim::Aim;
use crate::body::{BodyEntry, Measure, series};
use crate::data::AppData;
use crate::log::fmt_kg;
use crate::trends::trends;
use crate::units::Units;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const WEEK_MS: i64 = 7 * DAY_MS;
/// Weigh-ins move by half a percent from day to day, so the pace compares
/// averages of 7 days, over at most this many weeks.
const WINDOWS: i64 = 4;
/// The averages compared are at least this far apart.
const APART_MS: i64 = 14 * DAY_MS;
/// Weigh-ins that make a week's average hide an odd one.
const MANY: usize = 4;
/// People don't weigh in at the same minute: this much early still counts.
const EARLY_MS: i64 = DAY_MS / 2;
/// No pace from a weigh-in older than this.
const STALE_MS: i64 = 14 * DAY_MS;
/// Percent of bodyweight a week. Athletes losing about 0.7 gained lean mass,
/// and those losing about 1 did not (Garthe et al. 2011).
const FAST: f32 = 1.0;
/// Less than this either way is level.
const LEVEL: f32 = 0.25;
/// Body mass index under which an adult is underweight (World Health
/// Organization).
const UNDERWEIGHT: f32 = 18.5;
/// This year minus the year of birth, at which someone may still be 17.
const MAYBE_17: u8 = 18;
/// How far back the waist is compared.
const WAIST_MS: i64 = 12 * WEEK_MS;
/// A lift holds at this share of its first estimated max; a rep is about 3%.
const HOLDING: f32 = 0.95;

#[derive(Clone, Debug, PartialEq)]
pub struct GoalCard {
    pub title: &'static str,
    /// The big number with its unit, and what it is.
    pub number: Option<(String, String)>,
    pub line: Option<String>,
    pub lifts: String,
    pub hint: Option<&'static str>,
}

/// The card for the athlete's goal, if it has one. `date` formats a timestamp
/// in local time.
pub fn goal_card(d: &AppData, now_ms: i64, date: &dyn Fn(i64) -> String) -> Option<GoalCard> {
    let aim = d.settings.aim();
    let mut hint = None;
    let (number, line) = match aim {
        Aim::BuildMuscle | Aim::GetStronger => return None,
        Aim::ToneUp => waist(d, now_ms, date),
        Aim::LoseWeight => match not_advised(d, now_ms) {
            Some(why) => (None, Some(why.to_string())),
            None => {
                if d.settings.height_cm.is_none() {
                    hint = Some("Add your height in Body to check that losing weight suits you.");
                }
                bodyweight(d, now_ms, date)
            }
        },
    };
    Some(GoalCard {
        title: aim.name(),
        number,
        line,
        lifts: lifts(d, now_ms),
        hint,
    })
}

/// Why losing weight is one for a doctor, if it is: possibly under 18, or
/// already light for their height.
pub fn not_advised(d: &AppData, now_ms: i64) -> Option<&'static str> {
    if d.athlete(now_ms).age.is_some_and(|age| age <= MAYBE_17) {
        return Some("You're young to be cutting weight on your own. Talk to a doctor first.");
    }
    let metres = d.settings.height_cm? / 100.0;
    let weeks = weeks(&series(&d.body, Measure::Bodyweight));
    let (_, kg, _) = weeks.first()?;
    (kg / (metres * metres) < UNDERWEIGHT).then_some(
        "Your weight is already low for your height. Talk to a doctor before losing more.",
    )
}

/// The average time and weight of each 7 days with a weigh-in, and how many
/// there were, counted back from the latest, newest first.
fn weeks(entries: &[&BodyEntry]) -> Vec<(i64, f32, usize)> {
    let Some(latest) = entries.last() else {
        return Vec::new();
    };
    (0..WINDOWS)
        .filter_map(|i| {
            let week: Vec<_> = entries
                .iter()
                .filter(|e| (latest.at_ms - e.at_ms + EARLY_MS) / WEEK_MS == i)
                .collect();
            let n = week.len();
            (n > 0).then(|| {
                let at = week.iter().map(|e| latest.at_ms - e.at_ms).sum::<i64>() / n as i64;
                let kg = week.iter().map(|e| e.value).sum::<f32>() / n as f32;
                (latest.at_ms - at, kg, n)
            })
        })
        .collect()
}

type Lines = (Option<(String, String)>, Option<String>);

fn bodyweight(d: &AppData, now_ms: i64, date: &dyn Fn(i64) -> String) -> Lines {
    let units = d.settings.units;
    let entries = series(&d.body, Measure::Bodyweight);
    let weeks = weeks(&entries);
    let (Some(latest), Some(&(at, kg, n))) = (entries.last(), weeks.first()) else {
        return (None, Some(MORE.into()));
    };
    let text = |kg| {
        let value = Measure::Bodyweight.from_stored(kg, units);
        format!("{} {}", fmt_kg(value), units.weight())
    };
    let on = date(latest.at_ms);
    if now_ms - latest.at_ms > STALE_MS {
        let number = (text(latest.value), format!("on {on}"));
        return (Some(number), Some("Weigh in to see your pace.".into()));
    }
    let what = if at == latest.at_ms {
        format!("on {on}")
    } else if now_ms - latest.at_ms < 2 * DAY_MS {
        "average of your last 7 days".into()
    } else {
        format!("7-day average to {on}")
    };
    // The oldest week far enough back. A lone weigh-in may be an odd one, so
    // it isn't set against the average of a week with many.
    let base = weeks.iter().rev().find(|&&(then, _, m)| {
        at - then >= APART_MS - EARLY_MS && !(n.min(m) == 1 && n.max(m) >= MANY)
    });
    let line = match base {
        Some(&(then, before, _)) => {
            let a_week = (before - kg) / ((at - then) as f32 / WEEK_MS as f32);
            pace_line(a_week / before * 100.0, a_week, units)
        }
        None => MORE.into(),
    };
    (Some((text(kg), what)), Some(line))
}

const MORE: &str = "Weigh in a few times over the next 2 to 3 weeks to see your pace.";

/// The pace in words, from the loss a week in percent of bodyweight and in kg.
fn pace_line(percent: f32, kg: f32, units: Units) -> String {
    let percent = (percent * 100.0).round() / 100.0;
    let much = format!(
        "{} {} a week",
        fmt_kg(Measure::Bodyweight.from_stored(kg.abs(), units)),
        units.weight()
    );
    if percent > FAST {
        format!(
            "{much} down. That's fast: in a study of athletes, only those losing more slowly gained lean mass."
        )
    } else if percent >= LEVEL {
        format!("{much} down. Steady.")
    } else if percent >= -LEVEL {
        "About level.".into()
    } else {
        format!("{much} up.")
    }
}

fn waist(d: &AppData, now_ms: i64, date: &dyn Fn(i64) -> String) -> Lines {
    let units = d.settings.units;
    let entries = series(&d.body, Measure::Waist);
    let Some(latest) = entries.last() else {
        let line = "Measure your waist now and then to see it change.";
        return (None, Some(line.into()));
    };
    let read = |e: &BodyEntry| Measure::Waist.from_stored(e.value, units);
    let unit = units.length();
    let first = entries.iter().find(|e| e.at_ms >= now_ms - WAIST_MS);
    let what = match first {
        Some(first) if first.id != latest.id => {
            let since = date(first.at_ms);
            let change = read(latest) - read(first);
            let much = fmt_kg((change.abs() * 10.0).round() / 10.0);
            if much == "0" {
                format!("waist, the same as on {since}")
            } else {
                let way = if change < 0.0 { "down" } else { "up" };
                format!("waist, {much} {unit} {way} since {since}")
            }
        }
        _ => format!("waist on {}", date(latest.at_ms)),
    };
    (
        Some((format!("{} {unit}", fmt_kg(read(latest))), what)),
        None,
    )
}

fn lifts(d: &AppData, now_ms: i64) -> String {
    let all = trends(d, now_ms);
    if all.is_empty() {
        return "Lifts: shown once you've done a weighted lift twice lately.".into();
    }
    let holding = all
        .iter()
        .filter(|t| t.last >= t.first * HOLDING - 0.01)
        .count();
    format!("Lifts: {holding} of {} holding or up", all.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::BodyEntry;
    use crate::testkit::{DAY, NOW, athlete, date};

    /// An athlete with this goal and these entries, as (days ago, value).
    fn with(aim: Aim, measure: Measure, entries: &[(f32, f32)]) -> AppData {
        let mut d = AppData::default();
        d.settings.set_aim(aim);
        d.settings.height_cm = Some(180.0);
        for (i, &(ago, value)) in entries.iter().enumerate() {
            d.add_body(BodyEntry {
                id: i.to_string(),
                at_ms: NOW - (ago * DAY as f32) as i64,
                measure,
                value,
                deleted: false,
            });
        }
        d
    }

    fn weighed(entries: &[(f32, f32)]) -> AppData {
        with(Aim::LoseWeight, Measure::Bodyweight, entries)
    }

    /// Four weeks of daily weigh-ins from 80 kg, losing 0.5 kg a week.
    fn daily() -> Vec<(f32, f32)> {
        (0..28)
            .map(|day| (27.0 - day as f32, 80.0 - day as f32 * 0.5 / 7.0))
            .collect()
    }

    fn card(d: &AppData) -> GoalCard {
        goal_card(d, NOW, &date).expect("a card")
    }

    fn line(d: &AppData) -> String {
        card(d).line.expect("a line")
    }

    const MORE: &str = "Weigh in a few times over the next 2 to 3 weeks to see your pace.";

    #[test]
    fn no_card_for_the_existing_goals() {
        for aim in [Aim::BuildMuscle, Aim::GetStronger] {
            let d = with(aim, Measure::Bodyweight, &daily());
            assert_eq!(goal_card(&d, NOW, &date), None);
        }
    }

    #[test]
    fn pace_from_daily_weigh_ins() {
        let c = card(&weighed(&daily()));
        assert_eq!(c.title, "Lose weight");
        assert_eq!(
            c.number,
            Some(("78.3 kg".into(), "average of your last 7 days".into()))
        );
        assert_eq!(c.line.as_deref(), Some("0.5 kg a week down. Steady."));
        assert_eq!(c.hint, None);
    }

    #[test]
    fn pace_from_a_weigh_in_every_10_days() {
        let d = weighed(&[(20.0, 80.0), (10.0, 79.3), (0.0, 78.6)]);
        assert_eq!(line(&d), "0.5 kg a week down. Steady.");
        // One weigh-in is no average.
        assert_eq!(card(&d).number.unwrap().1, "on 9 Dec 2026");
    }

    #[test]
    fn no_pace_under_14_days_apart() {
        assert_eq!(line(&weighed(&[])), MORE);
        assert_eq!(card(&weighed(&[])).number, None);
        assert_eq!(line(&weighed(&[(0.0, 80.0)])), MORE);
        assert_eq!(line(&weighed(&[(13.0, 80.0), (0.0, 79.0)])), MORE);
        let two_weeks = "0.5 kg a week down. Steady.";
        assert_eq!(line(&weighed(&[(14.0, 80.0), (0.0, 79.0)])), two_weeks);
        // Weekly, a little earlier in the day each time.
        let weekly = [(13.9, 80.0), (6.95, 79.5), (0.0, 79.0)];
        assert_eq!(line(&weighed(&weekly)), two_weeks);
    }

    #[test]
    fn pace_bounds() {
        let say = |percent: f32| pace_line(percent, percent * 0.8, Units::Metric);
        let fast = "0.8 kg a week down. That's fast: in a study of athletes, only those losing more slowly gained lean mass.";
        assert_eq!(say(1.01), fast);
        assert_eq!(say(1.0), "0.8 kg a week down. Steady.");
        assert_eq!(say(0.25), "0.2 kg a week down. Steady.");
        assert_eq!(say(0.24), "About level.");
        assert_eq!(say(-0.25), "About level.");
        assert_eq!(say(-0.26), "0.2 kg a week up.");
        // The bound itself, from weigh-ins: 1% of 80 kg a week.
        let d = weighed(&[(14.0, 80.0), (0.0, 78.4)]);
        assert_eq!(line(&d), "0.8 kg a week down. Steady.");
    }

    #[test]
    fn one_odd_day_does_not_flip_it() {
        for odd in [1.5, -1.5] {
            let mut entries = daily();
            entries[27].1 += odd;
            assert!(line(&weighed(&entries)).ends_with("Steady."), "{odd}");
        }
    }

    #[test]
    fn one_odd_first_weigh_in_does_not_set_the_pace() {
        for odd in [1.5, -1.5] {
            // The weigh-in from setup, then daily ones from a week later.
            let setup = |days: i32| {
                let mut entries = vec![(days as f32, 80.0 + odd)];
                entries.extend(
                    (7..=days).map(|day| ((days - day) as f32, 80.0 - day as f32 * 0.5 / 7.0)),
                );
                line(&weighed(&entries))
            };
            for days in 20..26 {
                assert_eq!(setup(days), MORE, "day {days}, {odd}");
            }
            for days in 26..40 {
                assert!(setup(days).ends_with("Steady."), "day {days}, {odd}");
            }
            // Daily from the start, for every length.
            for days in 20..40 {
                let mut entries: Vec<_> = (0..=days)
                    .map(|day| ((days - day) as f32, 80.0 - day as f32 * 0.5 / 7.0))
                    .collect();
                entries[0].1 += odd;
                let line = line(&weighed(&entries));
                assert!(line.ends_with("Steady."), "day {days}, {odd}: {line}");
            }
        }
    }

    #[test]
    fn an_old_weigh_in_has_no_pace() {
        let d = weighed(&[(29.0, 80.0), (15.0, 79.0)]);
        let c = card(&d);
        assert_eq!(c.number, Some(("79 kg".into(), "on 24 Nov 2026".into())),);
        assert_eq!(c.line.as_deref(), Some("Weigh in to see your pace."));
    }

    #[test]
    fn an_average_from_last_week_says_when() {
        let d = weighed(&[(8.0, 80.0), (7.0, 79.0)]);
        assert_eq!(
            card(&d).number,
            Some(("79.5 kg".into(), "7-day average to 2 Dec 2026".into()))
        );
    }

    #[test]
    fn deleted_entries_do_not_count() {
        let mut d = weighed(&[(14.0, 80.0), (1.0, 60.0), (0.0, 79.0)]);
        d.delete_body("1");
        assert_eq!(line(&d), "0.5 kg a week down. Steady.");
    }

    #[test]
    fn in_pounds() {
        let mut d = weighed(&daily());
        d.settings.units = Units::Imperial;
        assert_eq!(card(&d).number.unwrap().0, "172.6 lb");
        assert_eq!(line(&d), "1.1 lb a week down. Steady.");
    }

    #[test]
    fn may_be_under_18() {
        let mut d = weighed(&daily());
        d.settings.height_cm = None;
        d.settings.born = Some(2026 - 18);
        let c = card(&d);
        assert_eq!((c.number, c.hint), (None, None));
        assert_eq!(
            c.line.as_deref(),
            Some("You're young to be cutting weight on your own. Talk to a doctor first.")
        );
        d.settings.born = Some(2026 - 19);
        assert_eq!(line(&d), "0.5 kg a week down. Steady.");
        // Toning has no such line.
        d.settings.born = Some(2026 - 16);
        d.settings.set_aim(Aim::ToneUp);
        assert!(line(&d).starts_with("Measure your waist"));
    }

    #[test]
    fn already_light() {
        let light =
            "Your weight is already low for your height. Talk to a doctor before losing more.";
        let mut d = weighed(&[(14.0, 55.0), (0.0, 53.4)]);
        d.settings.height_cm = Some(170.0);
        let c = card(&d);
        assert_eq!((c.number, c.line.as_deref()), (None, Some(light)));
        // An adult's line: someone young gets the other one.
        d.settings.born = Some(2026 - 16);
        assert!(line(&d).starts_with("You're young"));
        let mut d = weighed(&[(14.0, 54.0), (0.0, 53.5)]);
        d.settings.height_cm = Some(170.0);
        assert_eq!(card(&d).number.unwrap().0, "53.5 kg");
    }

    #[test]
    fn no_height_adds_the_hint() {
        let hint = Some("Add your height in Body to check that losing weight suits you.");
        let mut d = weighed(&daily());
        d.settings.height_cm = None;
        assert_eq!(card(&d).hint, hint);
        d.settings.set_aim(Aim::ToneUp);
        assert_eq!(card(&d).hint, None);
    }

    #[test]
    fn tone_up_shows_waist() {
        let number = |entries: &[(f32, f32)]| {
            let c = card(&with(Aim::ToneUp, Measure::Waist, entries));
            assert_eq!((c.title, c.line), ("Tone up", None));
            c.number.unwrap()
        };
        let waist = |cm: &str, what: &str| (cm.to_string(), what.to_string());
        assert_eq!(
            number(&[(83.0, 85.0), (40.0, 84.0), (0.0, 82.0)]),
            waist("82 cm", "waist, 3 cm down since 17 Sep 2026")
        );
        assert_eq!(
            number(&[(85.0, 85.0), (40.0, 84.0), (0.0, 82.0)]),
            waist("82 cm", "waist, 2 cm down since 30 Oct 2026")
        );
        assert_eq!(
            number(&[(40.0, 82.0), (0.0, 82.5)]),
            waist("82.5 cm", "waist, 0.5 cm up since 30 Oct 2026")
        );
        assert_eq!(
            number(&[(40.0, 82.0), (0.0, 82.0)]),
            waist("82 cm", "waist, the same as on 30 Oct 2026")
        );
        assert_eq!(
            number(&[(90.0, 82.0)]),
            waist("82 cm", "waist on 10 Sep 2026")
        );
        let none = card(&with(Aim::ToneUp, Measure::Waist, &[]));
        assert_eq!(none.number, None);
        assert_eq!(
            none.line.as_deref(),
            Some("Measure your waist now and then to see it change.")
        );
    }

    #[test]
    fn lifts_holding() {
        assert_eq!(
            card(&weighed(&[])).lifts,
            "Lifts: shown once you've done a weighted lift twice lately."
        );
        let squat_at = |share: f32| {
            let mut d = athlete(3, 2);
            d.settings.set_aim(Aim::LoseWeight);
            let last = d.logs.len() - 1;
            assert_eq!(d.logs[last].session_name, "Lower A");
            for e in &mut d.logs[last].exercises {
                if e.planned.exercise_id == "back-squat" {
                    e.sets.iter_mut().for_each(|s| s.weight_kg *= share);
                }
            }
            card(&d).lifts
        };
        let all = squat_at(1.0);
        let n = trends(&athlete(3, 2), NOW).len();
        assert_eq!(all, format!("Lifts: {n} of {n} holding or up"));
        assert_eq!(squat_at(0.95), all);
        assert_eq!(
            squat_at(0.94),
            format!("Lifts: {} of {n} holding or up", n - 1)
        );
    }
}
