//! The goals an athlete can pick. Lose weight and Tone up train exactly like
//! Build muscle: lifting helps keep muscle while dieting (Sardeli et al. 2018),
//! strength gains hold up in an energy deficit (Murphy and Koehler 2022), and
//! muscle growth is similar across loads (Lopez et al. 2021). They differ in what Progress shows.

use crate::program::{Goal, Settings};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    BuildMuscle,
    GetStronger,
    LoseWeight,
    ToneUp,
}

/// What a goal that trains like Build muscle follows on Progress. Stored next
/// to `Goal` and not as new values of it, which an older copy of the app
/// couldn't read: it would start empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Track {
    LoseWeight,
    ToneUp,
}

impl Aim {
    pub const ALL: [Aim; 4] = [
        Aim::BuildMuscle,
        Aim::GetStronger,
        Aim::LoseWeight,
        Aim::ToneUp,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Aim::BuildMuscle => "Build muscle",
            Aim::GetStronger => "Get stronger",
            Aim::LoseWeight => "Lose weight",
            Aim::ToneUp => "Tone up",
        }
    }

    /// Inside a sentence.
    pub fn phrase(self) -> &'static str {
        match self {
            Aim::BuildMuscle => "build muscle",
            Aim::GetStronger => "get stronger",
            Aim::LoseWeight => "lose weight",
            Aim::ToneUp => "tone up",
        }
    }

    /// What the coach writes in a change.
    pub fn key(self) -> &'static str {
        match self {
            Aim::BuildMuscle => "muscle",
            Aim::GetStronger => "strength",
            Aim::LoseWeight => "lose weight",
            Aim::ToneUp => "tone up",
        }
    }

    /// Shown under the goal in setup, for the goals that need explaining.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            Aim::BuildMuscle | Aim::GetStronger => None,
            Aim::LoseWeight => Some(
                "Same training as Build muscle: lifting helps you keep muscle while you lose weight. Progress shows your pace.",
            ),
            Aim::ToneUp => Some(
                "Same training as Build muscle: looking toned means more muscle, less fat, or both. Light weights have no special effect.",
            ),
        }
    }
}

impl Settings {
    pub fn aim(&self) -> Aim {
        match (self.goal, self.track) {
            (Goal::Strength, _) => Aim::GetStronger,
            (Goal::Hypertrophy, None) => Aim::BuildMuscle,
            (Goal::Hypertrophy, Some(Track::LoseWeight)) => Aim::LoseWeight,
            (Goal::Hypertrophy, Some(Track::ToneUp)) => Aim::ToneUp,
        }
    }

    pub fn set_aim(&mut self, aim: Aim) {
        (self.goal, self.track) = match aim {
            Aim::BuildMuscle => (Goal::Hypertrophy, None),
            Aim::GetStronger => (Goal::Strength, None),
            Aim::LoseWeight => (Goal::Hypertrophy, Some(Track::LoseWeight)),
            Aim::ToneUp => (Goal::Hypertrophy, Some(Track::ToneUp)),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::{Goal, Settings, Split, generate};

    fn with(aim: Aim) -> Settings {
        let mut s = Settings::default();
        s.set_aim(aim);
        s
    }

    #[test]
    fn set_aim_then_aim_gives_it_back() {
        for aim in Aim::ALL {
            assert_eq!(with(aim).aim(), aim);
        }
        let mut s = with(Aim::LoseWeight);
        s.set_aim(Aim::GetStronger);
        assert_eq!((s.goal, s.track), (Goal::Strength, None));
        s.set_aim(Aim::BuildMuscle);
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn strength_ignores_a_stray_track() {
        let s = Settings {
            goal: Goal::Strength,
            track: Some(Track::LoseWeight),
            ..Settings::default()
        };
        assert_eq!(s.aim(), Aim::GetStronger);
    }

    #[test]
    fn the_new_goals_plan_like_build_muscle() {
        for split in Split::ALL {
            for days in 2..=6 {
                let plan = |aim| {
                    generate(&Settings {
                        split,
                        days,
                        ..with(aim)
                    })
                };
                let muscle = plan(Aim::BuildMuscle);
                assert_eq!(plan(Aim::LoseWeight), muscle, "{split:?}, {days} days");
                assert_eq!(plan(Aim::ToneUp), muscle, "{split:?}, {days} days");
            }
        }
    }

    #[test]
    fn a_new_goal_is_saved_next_to_hypertrophy() {
        // Copies of the app from before these goals read only `goal`.
        let json = serde_json::to_string(&with(Aim::LoseWeight)).unwrap();
        assert!(json.contains(r#""goal":"Hypertrophy""#), "{json}");
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.aim(), Aim::LoseWeight);
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!json.contains("track"), "{json}");
    }

    #[test]
    fn only_the_new_goals_explain_themselves() {
        let hints = Aim::ALL.map(|a| a.hint().is_some());
        assert_eq!(hints, [false, false, true, true]);
    }
}
