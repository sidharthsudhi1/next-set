//! The muscle map: a front and a back figure, each muscle lit by a level from
//! 0 to 1. Drawn for one half and mirrored. Decorative for screen readers: the
//! words or bars beside it always say the same.

use engine::catalog::Muscle;
use engine::volume::{Volume, sets};
use leptos::prelude::*;

/// The right half of the outline, on a 100 by 204 grid with x = 50 the middle.
const OUTLINE: &str = "M49.6 3C56 3 59.5 7.5 59.3 13.5C59.1 18.5 57 22.3 54.8 24.3L55 29.5C58 32.5 63 33.6 67.5 35C73.5 36.8 76.8 41.5 77.2 48C77.6 54.5 79 60 80.6 66C82.4 72.5 84.6 80.5 86 88.5C87 91.5 89.2 94.5 89 98.5C88.8 102.5 86.6 105.6 84.6 105.2C82.4 104.8 81.6 100 81.2 95.5C78.8 88 75.6 81.5 73.4 75C71.6 69.5 70.6 64.5 69.4 60C69 67 67.4 73.5 66.6 80C66.4 86 68.6 91.5 69.8 98C71.4 107 71 118 69 128C67.8 134.5 66.8 139 67.2 145C68.6 152.5 68.6 160 66.4 168C64.8 175 63.6 182 63.6 188C63.6 191.5 67.2 194.5 69 197.2C69.6 199.4 67 200.4 63.6 200.2C60 200 57.2 198.6 56.8 195C56.6 189 56.8 183 56.2 177C55.2 169 53.4 161 53.6 152C53.7 146.5 54.4 142 53.8 136C53 126 51.6 116 49.6 107Z";

const FRONT: [(Muscle, &str); 6] = [
    (
        Muscle::Shoulders,
        "M66 35.6C72.4 36.6 76.2 41 76.6 47.6C76.8 50.6 76 52.6 74.6 53.4C73.4 48.6 70.6 44.6 66.6 42.4C64.6 41.2 63.4 38.6 62.6 35.4C63.8 35.2 64.8 35.3 66 35.6Z",
    ),
    (
        Muscle::Chest,
        "M51 38.4C54.6 36.4 59.4 36.2 62 37.4C63.4 41 66.2 43.8 69 46C69.4 50.6 67.8 55 63.6 57C59.4 58.8 53.8 58.2 51 55.6Z",
    ),
    (
        Muscle::Biceps,
        "M75.2 54.6C77 54.8 77.8 58 78.8 62C79.8 66 80 70 78.4 71.8C76.4 72.4 74 69.4 72.6 65.4C71.4 61.8 71 57.6 71.4 54C72.6 53.4 73.8 54 75.2 54.6Z",
    ),
    (
        Muscle::Abs,
        "M51 59.6C54 61.2 57.6 61.4 60.2 60.6C61 66 60.6 72 60.4 78C60.2 85 58.6 92 55.4 98C54 100.4 52.4 102 51 102.6Z",
    ),
    (
        Muscle::Quads,
        "M66.2 92C68.6 98 69.8 106 69.2 115C68.6 124 66.6 132 65 138.4C63.6 140.4 61.6 140 60.6 138C59.8 135.4 58.8 136.8 57.4 138.6C55.6 139 54.8 136 54.4 132C53.6 123.6 52.4 115 52 107.6C57 104.4 62.4 98.6 66.2 92Z",
    ),
    (
        Muscle::Calves,
        "M65.6 148C67.6 153 67.4 160.4 65.6 167C64.6 170.8 63.4 173.6 62.6 173C61.4 168 61.6 155 63 148.4C63.8 146.6 65 146.6 65.6 148ZM56.2 149C57.8 152 58.6 158 58.4 164C58.2 168 57.6 170.6 57 170C55.6 165 54.6 157.4 55 151C55.2 148.8 55.6 148 56.2 149Z",
    ),
];

const BACK: [(Muscle, &str); 6] = [
    (
        Muscle::Back,
        "M51 25.6L53.8 26C54.2 31 58.4 33.8 63.4 35.6C61.6 38 62.6 42.4 66 45.4C67.8 47 69 48.4 69.2 50.4C69.4 58 66.8 66 62.6 72.6C60.6 76 57.6 79.6 55.4 84C53.8 87 52.4 88.6 51 89Z",
    ),
    (
        Muscle::Shoulders,
        "M65.2 36C72 36.6 76.2 41 76.6 47.6C76.8 50.4 75.8 52.4 74.4 52.6C73 49.6 70.8 47 67.6 44.6C64.6 42.2 63.4 39.2 65.2 36Z",
    ),
    (
        Muscle::Triceps,
        "M71.2 49.6C73.4 52 75.6 54 77 55.6C78 59.6 79.4 64.4 80 69C79.6 72.6 77.8 73.6 76.2 71.6C73.4 67.6 71.4 61 70.8 55C70.6 52.8 70.6 50.6 71.2 49.6Z",
    ),
    (
        Muscle::Glutes,
        "M51 91C54.8 88.6 60.4 86.4 65.4 86.6C68 92 69.6 97.6 69.4 103.4C67.4 109 61.8 111.4 56.4 110.4C53.6 109.8 51.8 108 51 105.6Z",
    ),
    (
        Muscle::Hamstrings,
        "M52.4 111.4C57.6 113.6 64.4 112.8 69 108.6C69.8 117 68 126.4 66.2 134C65.6 138 65 141 63.8 142.4C62.4 140 61.4 136 60.4 132.6C59.4 136 58.4 140 56.4 142.6C55 141 54.8 137 54.4 132C53.8 125 53 118 52.4 111.4Z",
    ),
    (
        Muscle::Calves,
        "M60.4 145C61.6 143.4 64.4 143 66 145.4C68.2 151.4 68 158.4 65.8 164C64.6 167.4 62.4 168.6 61 166C60.2 164.6 60 164.6 59.4 166.4C58 168.6 56.2 167 55.4 163C54.2 157 53.8 150.6 55 146.4C56.6 143.4 59.2 143.4 60.4 145Z",
    ),
];

/// Lines inside the abs and quads, in the ground's colour.
const FRONT_LINES: &str = "M50 69H60.8M50 78H60.6M50 87H59.4M62.4 101C64 112 63.6 124 60.8 135";
/// Under the shoulder blade, where the traps and lats part.
const BACK_LINES: &str = "M50 62C55 57 61 50 65.6 44.8";

/// A muscle with any work at all stays visible next to one with none.
fn opacity(level: f32) -> f32 {
    0.3 + 0.7 * level
}

fn half(
    muscles: &[(Muscle, &'static str)],
    lines: &'static str,
    level: &impl Fn(Muscle) -> f32,
) -> AnyView {
    let parts = muscles
        .iter()
        .map(|&(m, d)| {
            let v = level(m).clamp(0.0, 1.0);
            let fill = if v > 0.0 {
                format!("{:.2}", opacity(v))
            } else {
                "1".to_string()
            };
            view! {
                <path
                    class="m"
                    class:on={v > 0.0}
                    class:met={v >= 1.0}
                    data-muscle=m.name()
                    data-level=format!("{v:.2}")
                    fill-opacity=fill
                    d=d
                />
            }
        })
        .collect_view();
    view! {
        <path class="body" d=OUTLINE />
        {parts}
        <path class="lines" d=lines />
    }
    .into_any()
}

/// Both figures, front first.
pub fn body_map(level: impl Fn(Muscle) -> f32) -> AnyView {
    const MIRROR: &str = "matrix(-1 0 0 1 100 0)";
    view! {
        <svg class="body-map" viewBox="8 1 176 201" aria-hidden="true" focusable="false">
            <g>
                {half(&FRONT, FRONT_LINES, &level)}
                <g transform=MIRROR>{half(&FRONT, FRONT_LINES, &level)}</g>
            </g>
            <g transform="translate(92 0)">
                {half(&BACK, BACK_LINES, &level)}
                <g transform=MIRROR>{half(&BACK, BACK_LINES, &level)}</g>
            </g>
        </svg>
    }
    .into_any()
}

/// The map for some sets, against the muscle that gets the most. Nothing
/// without a hard set, as after a workout of warm-ups only.
pub fn share_map(volume: &Volume) -> AnyView {
    let top = volume.values().copied().fold(0.0, f32::max);
    if top <= 0.0 {
        return ().into_any();
    }
    // Just under 1: "met" is for a weekly target, not the busiest muscle.
    body_map(|m| (sets(volume, m) / top).min(0.99))
}
