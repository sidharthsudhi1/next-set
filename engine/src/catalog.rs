//! Exercise catalogue. Within a movement pattern, list order is preference
//! order: the generator rotates through it to vary sessions across the week.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Muscle {
    Chest,
    Back,
    Shoulders,
    Biceps,
    Triceps,
    Quads,
    Hamstrings,
    Glutes,
    Calves,
    Abs,
}

impl Muscle {
    pub const ALL: [Muscle; 10] = [
        Muscle::Chest,
        Muscle::Back,
        Muscle::Shoulders,
        Muscle::Biceps,
        Muscle::Triceps,
        Muscle::Quads,
        Muscle::Hamstrings,
        Muscle::Glutes,
        Muscle::Calves,
        Muscle::Abs,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Muscle::Chest => "Chest",
            Muscle::Back => "Back",
            Muscle::Shoulders => "Shoulders",
            Muscle::Biceps => "Biceps",
            Muscle::Triceps => "Triceps",
            Muscle::Quads => "Quads",
            Muscle::Hamstrings => "Hamstrings",
            Muscle::Glutes => "Glutes",
            Muscle::Calves => "Calves",
            Muscle::Abs => "Abs",
        }
    }

    /// Large muscles (tier 1) get volume first when session time runs short.
    pub fn tier(self) -> u8 {
        match self {
            Muscle::Biceps | Muscle::Triceps | Muscle::Calves | Muscle::Abs => 2,
            _ => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Equipment {
    Barbell,
    Dumbbell,
    Cable,
    Machine,
    PullUpBar,
    Bench,
}

impl Equipment {
    pub const ALL: [Equipment; 6] = [
        Equipment::Barbell,
        Equipment::Dumbbell,
        Equipment::Cable,
        Equipment::Machine,
        Equipment::PullUpBar,
        Equipment::Bench,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Equipment::Barbell => "Barbell",
            Equipment::Dumbbell => "Dumbbells",
            Equipment::Cable => "Cable station",
            Equipment::Machine => "Machines",
            Equipment::PullUpBar => "Pull-up bar",
            Equipment::Bench => "Bench",
        }
    }
}

/// A joint to spare, say while an old injury settles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Joint {
    Shoulders,
    Elbows,
    Wrists,
    LowerBack,
    Knees,
}

impl Joint {
    pub const ALL: [Joint; 5] = [
        Joint::Shoulders,
        Joint::Elbows,
        Joint::Wrists,
        Joint::LowerBack,
        Joint::Knees,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Joint::Shoulders => "Shoulders",
            Joint::Elbows => "Elbows",
            Joint::Wrists => "Wrists",
            Joint::LowerBack => "Lower back",
            Joint::Knees => "Knees",
        }
    }
}

/// Joints an exercise loads most: deep loaded knee bends, heavy hinges and
/// bent-over rows for the back, pressing overhead or into a deep stretch for
/// the shoulders, extensions behind the head and straight bars for elbows and
/// wrists. Machines with an adjustable range are left in.
pub fn strains(id: &str) -> &'static [Joint] {
    use Joint::*;
    match id {
        "back-squat" => &[Knees, LowerBack],
        "hack-squat" | "bulgarian-split-squat" | "goblet-squat" | "split-squat" => &[Knees],
        "deadlift" | "romanian-deadlift" | "db-romanian-deadlift" | "barbell-row" => &[LowerBack],
        "bench-press"
        | "db-fly"
        | "overhead-press"
        | "db-shoulder-press"
        | "machine-shoulder-press" => &[Shoulders],
        "pike-push-up" => &[Shoulders, Wrists],
        "bench-dip" => &[Shoulders, Elbows, Wrists],
        "overhead-cable-extension" | "db-overhead-extension" => &[Elbows],
        "barbell-curl" => &[Elbows, Wrists],
        "push-up" => &[Wrists],
        _ => &[],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Squat,
    Hinge,
    HipThrust,
    LegCurl,
    LegExtension,
    HorizontalPush,
    ChestFly,
    VerticalPush,
    VerticalPull,
    HorizontalPull,
    LateralRaise,
    RearDelt,
    Curl,
    TricepsExtension,
    CalfRaise,
    Core,
}

#[derive(Debug)]
pub struct Exercise {
    pub id: &'static str,
    pub name: &'static str,
    pub pattern: Pattern,
    pub primary: Muscle,
    /// Helper muscles. Each set counts as half a set for them.
    pub secondary: &'static [Muscle],
    /// Everything listed must be available. Empty means bodyweight.
    pub equipment: &'static [Equipment],
    pub compound: bool,
    /// Barbell lift trained heavy for the strength goal.
    pub main_lift: bool,
}

/// What the number on a set means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    /// Everything on the bar, the bar included.
    Barbell,
    /// One dumbbell, even when both hands share it.
    Dumbbell,
    /// The weight picked on a cable or machine.
    Stack,
    /// No weight to pick: the body is the load.
    Bodyweight,
}

impl Load {
    /// One line for the workout screen, or nothing for bodyweight work.
    pub fn note(self) -> Option<&'static str> {
        match self {
            Load::Barbell => Some("Total weight, bar included."),
            Load::Dumbbell => Some("Weight of one dumbbell."),
            Load::Stack => Some("Weight on the stack."),
            Load::Bodyweight => None,
        }
    }
}

impl Exercise {
    pub fn load(&self) -> Load {
        let uses = |q| self.equipment.contains(&q);
        if uses(Equipment::Barbell) {
            Load::Barbell
        } else if uses(Equipment::Dumbbell) {
            Load::Dumbbell
        } else if uses(Equipment::Cable) || uses(Equipment::Machine) {
            Load::Stack
        } else {
            Load::Bodyweight
        }
    }
}

pub fn exercise(id: &str) -> Option<&'static Exercise> {
    CATALOG.iter().find(|e| e.id == id)
}

/// Exercises that can stand in for `id`: same movement pattern, doable with
/// `equipment`, in preference order.
pub fn alternatives(id: &str, equipment: &[Equipment]) -> Vec<&'static Exercise> {
    let Some(ex) = exercise(id) else {
        return Vec::new();
    };
    CATALOG
        .iter()
        .filter(|e| e.pattern == ex.pattern && e.id != id)
        .filter(|e| e.equipment.iter().all(|q| equipment.contains(q)))
        .collect()
}

const fn compound(
    id: &'static str,
    name: &'static str,
    pattern: Pattern,
    primary: Muscle,
    secondary: &'static [Muscle],
    equipment: &'static [Equipment],
) -> Exercise {
    Exercise {
        id,
        name,
        pattern,
        primary,
        secondary,
        equipment,
        compound: true,
        main_lift: false,
    }
}

const fn main_lift(
    id: &'static str,
    name: &'static str,
    pattern: Pattern,
    primary: Muscle,
    secondary: &'static [Muscle],
    equipment: &'static [Equipment],
) -> Exercise {
    Exercise {
        main_lift: true,
        ..compound(id, name, pattern, primary, secondary, equipment)
    }
}

const fn isolation(
    id: &'static str,
    name: &'static str,
    pattern: Pattern,
    primary: Muscle,
    equipment: &'static [Equipment],
) -> Exercise {
    Exercise {
        id,
        name,
        pattern,
        primary,
        secondary: &[],
        equipment,
        compound: false,
        main_lift: false,
    }
}

use Equipment as E;
use Muscle as M;
use Pattern as P;

#[rustfmt::skip] // One exercise per line reads like a table.
pub static CATALOG: &[Exercise] = &[
    // Squat: quads, glutes help.
    main_lift("back-squat", "Back Squat", P::Squat, M::Quads, &[M::Glutes], &[E::Barbell]),
    compound("leg-press", "Leg Press", P::Squat, M::Quads, &[M::Glutes], &[E::Machine]),
    compound("hack-squat", "Hack Squat", P::Squat, M::Quads, &[M::Glutes], &[E::Machine]),
    compound("bulgarian-split-squat", "Bulgarian Split Squat", P::Squat, M::Quads, &[M::Glutes], &[E::Dumbbell, E::Bench]),
    compound("goblet-squat", "Goblet Squat", P::Squat, M::Quads, &[M::Glutes], &[E::Dumbbell]),
    compound("split-squat", "Bodyweight Split Squat", P::Squat, M::Quads, &[M::Glutes], &[]),
    // Hinge: hamstrings, glutes help.
    compound("romanian-deadlift", "Romanian Deadlift", P::Hinge, M::Hamstrings, &[M::Glutes], &[E::Barbell]),
    compound("db-romanian-deadlift", "Dumbbell Romanian Deadlift", P::Hinge, M::Hamstrings, &[M::Glutes], &[E::Dumbbell]),
    main_lift("deadlift", "Deadlift", P::Hinge, M::Hamstrings, &[M::Glutes], &[E::Barbell]),
    compound("single-leg-rdl", "Single-Leg Romanian Deadlift", P::Hinge, M::Hamstrings, &[M::Glutes], &[]),
    // Glutes.
    isolation("hip-thrust", "Barbell Hip Thrust", P::HipThrust, M::Glutes, &[E::Barbell, E::Bench]),
    isolation("db-hip-thrust", "Dumbbell Hip Thrust", P::HipThrust, M::Glutes, &[E::Dumbbell, E::Bench]),
    isolation("cable-pull-through", "Cable Pull-Through", P::HipThrust, M::Glutes, &[E::Cable]),
    isolation("glute-bridge", "Glute Bridge", P::HipThrust, M::Glutes, &[]),
    // Hamstring curls.
    isolation("seated-leg-curl", "Seated Leg Curl", P::LegCurl, M::Hamstrings, &[E::Machine]),
    isolation("lying-leg-curl", "Lying Leg Curl", P::LegCurl, M::Hamstrings, &[E::Machine]),
    isolation("slider-leg-curl", "Slider Leg Curl", P::LegCurl, M::Hamstrings, &[]),
    // Quad isolation.
    isolation("leg-extension", "Leg Extension", P::LegExtension, M::Quads, &[E::Machine]),
    // Horizontal press: chest, triceps and front delts help.
    main_lift("bench-press", "Bench Press", P::HorizontalPush, M::Chest, &[M::Triceps, M::Shoulders], &[E::Barbell, E::Bench]),
    compound("incline-db-press", "Incline Dumbbell Press", P::HorizontalPush, M::Chest, &[M::Triceps, M::Shoulders], &[E::Dumbbell, E::Bench]),
    compound("machine-chest-press", "Machine Chest Press", P::HorizontalPush, M::Chest, &[M::Triceps, M::Shoulders], &[E::Machine]),
    compound("db-bench-press", "Dumbbell Bench Press", P::HorizontalPush, M::Chest, &[M::Triceps, M::Shoulders], &[E::Dumbbell, E::Bench]),
    compound("push-up", "Push-Up", P::HorizontalPush, M::Chest, &[M::Triceps, M::Shoulders], &[]),
    // Chest isolation.
    isolation("cable-fly", "Cable Fly", P::ChestFly, M::Chest, &[E::Cable]),
    isolation("pec-deck", "Pec Deck", P::ChestFly, M::Chest, &[E::Machine]),
    isolation("db-fly", "Dumbbell Fly", P::ChestFly, M::Chest, &[E::Dumbbell, E::Bench]),
    // Overhead press: delts, triceps help.
    main_lift("overhead-press", "Overhead Press", P::VerticalPush, M::Shoulders, &[M::Triceps], &[E::Barbell]),
    compound("db-shoulder-press", "Dumbbell Shoulder Press", P::VerticalPush, M::Shoulders, &[M::Triceps], &[E::Dumbbell]),
    compound("machine-shoulder-press", "Machine Shoulder Press", P::VerticalPush, M::Shoulders, &[M::Triceps], &[E::Machine]),
    compound("pike-push-up", "Pike Push-Up", P::VerticalPush, M::Shoulders, &[M::Triceps], &[]),
    // Vertical pull: lats, biceps help.
    compound("lat-pulldown", "Lat Pulldown", P::VerticalPull, M::Back, &[M::Biceps], &[E::Cable]),
    compound("pull-up", "Pull-Up", P::VerticalPull, M::Back, &[M::Biceps], &[E::PullUpBar]),
    // Rows: upper back, biceps help.
    compound("seated-cable-row", "Seated Cable Row", P::HorizontalPull, M::Back, &[M::Biceps], &[E::Cable]),
    compound("chest-supported-row", "Chest-Supported Dumbbell Row", P::HorizontalPull, M::Back, &[M::Biceps], &[E::Dumbbell, E::Bench]),
    compound("barbell-row", "Barbell Row", P::HorizontalPull, M::Back, &[M::Biceps], &[E::Barbell]),
    compound("one-arm-db-row", "One-Arm Dumbbell Row", P::HorizontalPull, M::Back, &[M::Biceps], &[E::Dumbbell, E::Bench]),
    compound("doorway-row", "Doorway Row", P::HorizontalPull, M::Back, &[M::Biceps], &[]),
    // Side delts.
    isolation("db-lateral-raise", "Dumbbell Lateral Raise", P::LateralRaise, M::Shoulders, &[E::Dumbbell]),
    isolation("cable-lateral-raise", "Cable Lateral Raise", P::LateralRaise, M::Shoulders, &[E::Cable]),
    isolation("machine-lateral-raise", "Machine Lateral Raise", P::LateralRaise, M::Shoulders, &[E::Machine]),
    // Rear delts.
    isolation("reverse-pec-deck", "Reverse Pec Deck", P::RearDelt, M::Shoulders, &[E::Machine]),
    isolation("face-pull", "Face Pull", P::RearDelt, M::Shoulders, &[E::Cable]),
    isolation("db-rear-delt-fly", "Dumbbell Rear Delt Fly", P::RearDelt, M::Shoulders, &[E::Dumbbell]),
    // Biceps.
    isolation("db-curl", "Dumbbell Curl", P::Curl, M::Biceps, &[E::Dumbbell]),
    isolation("cable-curl", "Cable Curl", P::Curl, M::Biceps, &[E::Cable]),
    isolation("incline-db-curl", "Incline Dumbbell Curl", P::Curl, M::Biceps, &[E::Dumbbell, E::Bench]),
    isolation("barbell-curl", "Barbell Curl", P::Curl, M::Biceps, &[E::Barbell]),
    // Triceps.
    isolation("overhead-cable-extension", "Overhead Cable Extension", P::TricepsExtension, M::Triceps, &[E::Cable]),
    isolation("cable-pushdown", "Cable Pushdown", P::TricepsExtension, M::Triceps, &[E::Cable]),
    isolation("db-overhead-extension", "Dumbbell Overhead Extension", P::TricepsExtension, M::Triceps, &[E::Dumbbell]),
    isolation("bench-dip", "Bench Dip", P::TricepsExtension, M::Triceps, &[E::Bench]),
    isolation("diamond-push-up", "Diamond Push-Up", P::TricepsExtension, M::Triceps, &[]),
    // Calves.
    isolation("standing-calf-raise", "Standing Calf Raise", P::CalfRaise, M::Calves, &[E::Machine]),
    isolation("leg-press-calf-raise", "Leg Press Calf Raise", P::CalfRaise, M::Calves, &[E::Machine]),
    isolation("db-calf-raise", "Dumbbell Calf Raise", P::CalfRaise, M::Calves, &[E::Dumbbell]),
    isolation("single-leg-calf-raise", "Single-Leg Calf Raise", P::CalfRaise, M::Calves, &[]),
    // Abs.
    isolation("cable-crunch", "Cable Crunch", P::Core, M::Abs, &[E::Cable]),
    isolation("hanging-knee-raise", "Hanging Knee Raise", P::Core, M::Abs, &[E::PullUpBar]),
    isolation("crunch", "Crunch", P::Core, M::Abs, &[]),
];

#[cfg(test)]
mod tests {
    #[test]
    fn joint_strain_names_real_exercises() {
        let named = [
            "back-squat",
            "hack-squat",
            "bulgarian-split-squat",
            "goblet-squat",
            "split-squat",
            "deadlift",
            "romanian-deadlift",
            "db-romanian-deadlift",
            "barbell-row",
            "bench-press",
            "db-fly",
            "overhead-press",
            "db-shoulder-press",
            "machine-shoulder-press",
            "pike-push-up",
            "bench-dip",
            "overhead-cable-extension",
            "db-overhead-extension",
            "barbell-curl",
            "push-up",
        ];
        for id in named {
            assert!(
                super::exercise(id).is_some(),
                "{id} is not in the catalogue"
            );
            assert!(!super::strains(id).is_empty(), "{id} strains nothing");
        }
        let strained = super::CATALOG
            .iter()
            .filter(|e| !super::strains(e.id).is_empty())
            .count();
        assert_eq!(strained, named.len());
    }

    use super::*;

    #[test]
    fn alternatives_share_the_pattern_and_fit_the_equipment() {
        let alts = alternatives("bench-press", &[Equipment::Dumbbell, Equipment::Bench]);
        let ids: Vec<_> = alts.iter().map(|e| e.id).collect();
        assert_eq!(ids, ["incline-db-press", "db-bench-press", "push-up"]);
        assert!(alternatives("nope", &Equipment::ALL).is_empty());
        // Every exercise has at least one bodyweight-or-full-gym stand-in.
        for e in CATALOG {
            assert!(!alternatives(e.id, &Equipment::ALL).is_empty() || e.id == "leg-extension");
        }
    }

    #[test]
    fn the_load_says_what_the_weight_means() {
        let load = |id| exercise(id).unwrap().load();
        assert_eq!(load("bench-press"), Load::Barbell);
        assert_eq!(load("hip-thrust"), Load::Barbell);
        assert_eq!(load("db-curl"), Load::Dumbbell);
        assert_eq!(load("goblet-squat"), Load::Dumbbell);
        assert_eq!(load("bulgarian-split-squat"), Load::Dumbbell);
        assert_eq!(load("lat-pulldown"), Load::Stack);
        assert_eq!(load("leg-press"), Load::Stack);
        assert_eq!(load("push-up"), Load::Bodyweight);
        assert_eq!(load("pull-up"), Load::Bodyweight);
        assert_eq!(load("bench-dip"), Load::Bodyweight);
        assert_eq!(Load::Barbell.note(), Some("Total weight, bar included."));
        assert_eq!(Load::Dumbbell.note(), Some("Weight of one dumbbell."));
        assert_eq!(Load::Stack.note(), Some("Weight on the stack."));
        assert_eq!(Load::Bodyweight.note(), None);
    }

    #[test]
    fn ids_are_unique_and_resolvable() {
        for (i, a) in CATALOG.iter().enumerate() {
            assert!(
                CATALOG[i + 1..].iter().all(|b| b.id != a.id),
                "duplicate id {}",
                a.id
            );
            assert!(exercise(a.id).is_some());
            assert!(
                !a.secondary.contains(&a.primary),
                "{} lists its main muscle as a helper",
                a.id
            );
        }
    }
}
