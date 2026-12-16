//! Exhaustive checks: every equipment combination, goal, day count, session
//! length and volume target must give a valid, deterministic, honest plan.

use super::*;

fn equipment_sets() -> Vec<Vec<Equipment>> {
    (0u8..64)
        .map(|mask| {
            Equipment::ALL
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, &e)| e)
                .collect()
        })
        .collect()
}

fn check(s: &Settings, plan: &Plan) {
    let ctx = format!("{s:?}");
    let cap = u32::from(s.session_minutes.clamp(30, 120)) * 60;
    assert_eq!(
        plan.sessions.len(),
        usize::from(s.days.clamp(2, 6)),
        "{ctx}"
    );

    for session in &plan.sessions {
        assert!(
            !session.exercises.is_empty(),
            "{ctx}: {} is empty",
            session.name
        );
        assert!(
            session.seconds() <= cap,
            "{ctx}: {} runs past {cap} s",
            session.name
        );
        let mut seen = Vec::new();
        for pe in &session.exercises {
            let ex = exercise(&pe.exercise_id).expect("plan uses catalogue ids");
            assert!(
                s.allows(ex),
                "{ctx}: {} needs equipment not owned or strains a spared joint",
                ex.id
            );
            assert!(
                !seen.contains(&ex.id),
                "{ctx}: {} twice in {}",
                ex.id,
                session.name
            );
            seen.push(ex.id);
            // Power days (PHUL, PHAT) dose their lifts for strength.
            let goal = if session.name.contains("Power") {
                Goal::Strength
            } else {
                s.goal
            };
            let rx = prescription(goal, ex);
            assert!(
                (rx.min_sets..=rx.max_sets).contains(&pe.sets),
                "{ctx}: {} has {} sets",
                ex.id,
                pe.sets
            );
            assert_eq!(
                (pe.rep_min, pe.rep_max, pe.rir_min, pe.rir_max, pe.rest_s),
                (rx.reps.0, rx.reps.1, rx.rir.0, rx.rir.1, rx.rest_s),
                "{ctx}: {} dose",
                ex.id
            );
            assert!(
                pe.rir_max <= 3 && pe.rest_s >= 90,
                "{ctx}: {} breaks effort/rest rules",
                ex.id
            );
        }
    }

    let volume = plan_volume(&plan.sessions);
    let frequency = plan_frequency(&plan.sessions);
    for m in Muscle::ALL {
        let short = sets(&volume, m) < s.target(m);
        let rare = frequency.get(&m).copied().unwrap_or(0) < 2;
        // A warning appears exactly when a target is missed.
        let named = plan
            .warnings
            .iter()
            .filter(|w| w.starts_with(&format!("{}:", m.name())))
            .count();
        assert_eq!(
            named,
            usize::from(short) + usize::from(rare),
            "{ctx}: warnings for {m:?}"
        );
        // The generator only stops short when no slot for that muscle can take another set.
        if short {
            for session in &plan.sessions {
                for pe in &session.exercises {
                    let ex = exercise(&pe.exercise_id).unwrap();
                    let room = session.seconds() + WORK_SECONDS + u32::from(pe.rest_s) <= cap;
                    let goal = if session.name.contains("Power") {
                        Goal::Strength
                    } else {
                        s.goal
                    };
                    assert!(
                        ex.primary != m || pe.sets >= prescription(goal, ex).max_sets || !room,
                        "{ctx}: {m:?} is short but {} in {} could take a set",
                        ex.id,
                        session.name
                    );
                }
            }
        }
    }
}

#[test]
fn every_combination_gives_a_valid_honest_plan() {
    let mut plans = 0;
    for equipment in equipment_sets() {
        for goal in [Goal::Hypertrophy, Goal::Strength] {
            for days in 2..=6 {
                for session_minutes in [30, 45, 60, 75, 90, 120] {
                    for weekly_sets in [10, 15, 20] {
                        let s = Settings {
                            goal,
                            days,
                            session_minutes,
                            weekly_sets,
                            equipment: equipment.clone(),
                            ..Settings::default()
                        };
                        let plan = generate(&s);
                        check(&s, &plan);
                        assert_eq!(plan, generate(&s), "{s:?}: not deterministic");
                        plans += 1;
                    }
                }
            }
        }
    }
    assert_eq!(plans, 64 * 2 * 5 * 6 * 3);
}

#[test]
fn every_split_gives_a_valid_honest_plan() {
    let mut plans = 0;
    for split in Split::ALL {
        for equipment in equipment_sets() {
            for goal in [Goal::Hypertrophy, Goal::Strength] {
                for days in 2..=6 {
                    for session_minutes in [45, 60, 90] {
                        for weekly_sets in [10, 20] {
                            let s = Settings {
                                split,
                                goal,
                                days,
                                session_minutes,
                                weekly_sets,
                                equipment: equipment.clone(),
                                ..Settings::default()
                            };
                            let plan = generate(&s);
                            check(&s, &plan);
                            assert_eq!(plan, generate(&s), "{s:?}: not deterministic");
                            // A split that doesn't fit the days says so.
                            let fell_back = plan.warnings.iter().any(|w| w.contains("needs"));
                            assert_eq!(fell_back, !split.fits(days), "{s:?}");
                            plans += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(plans, Split::ALL.len() * 64 * 2 * 5 * 3 * 2);
}

#[test]
fn spared_joints_and_focus_muscles_keep_plans_valid_and_honest() {
    let focuses = std::iter::once(None).chain(Muscle::ALL.map(Some));
    for focus in focuses {
        for mask in 0u8..32 {
            let spare: Vec<Joint> = Joint::ALL
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, &j)| j)
                .collect();
            for (days, equipment) in [
                (3, vec![]),
                (4, Equipment::ALL.to_vec()),
                (6, vec![Equipment::Dumbbell]),
            ] {
                let s = Settings {
                    days,
                    equipment,
                    spare: spare.clone(),
                    focus: focus.into_iter().collect(),
                    weekly_sets: 15,
                    ..Settings::default()
                };
                check(&s, &generate(&s));
            }
        }
    }
}

#[test]
fn out_of_range_settings_are_clamped() {
    let base = Settings::default();
    for days in [0, 1, 7, u8::MAX] {
        let s = Settings {
            days,
            ..base.clone()
        };
        check(&s, &generate(&s));
    }
    for session_minutes in [0, 10, 500, u16::MAX] {
        let s = Settings {
            session_minutes,
            ..base.clone()
        };
        check(&s, &generate(&s));
    }
    for weekly_sets in [0, 5, 25, u8::MAX] {
        let s = Settings {
            weekly_sets,
            ..base.clone()
        };
        check(&s, &generate(&s));
    }
}

#[test]
fn duplicate_equipment_entries_change_nothing() {
    let doubled = Settings {
        equipment: [Equipment::ALL, Equipment::ALL].concat(),
        ..Settings::default()
    };
    assert_eq!(generate(&doubled), generate(&Settings::default()));
}

#[test]
fn every_catalogue_pattern_used_by_a_template_has_a_bodyweight_or_gym_option() {
    for day in [
        Day::FullBody,
        Day::Upper,
        Day::Lower,
        Day::Push,
        Day::Pull,
        Day::Legs,
        Day::ChestBack,
        Day::ShouldersArms,
        Day::Chest,
        Day::Back,
        Day::Shoulders,
        Day::Arms,
        Day::UpperPower,
        Day::LowerPower,
        Day::UpperHypertrophy,
        Day::LowerHypertrophy,
        Day::BackShoulders,
        Day::ChestArms,
    ] {
        for variant in 0..3 {
            for pattern in day.slots(variant) {
                assert!(
                    pick(pattern, &Settings::default(), Goal::Hypertrophy, variant).is_some(),
                    "{pattern:?} has no full-gym exercise"
                );
            }
        }
    }
}
