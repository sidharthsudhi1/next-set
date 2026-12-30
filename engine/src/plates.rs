//! Plate maths for barbell lifts: what goes on each side of the bar, and
//! ramp sets that only ever add plates on the way to the working weight.

/// The plates in a gym with kilograms, heaviest first.
pub const PLATES_KG: [f32; 7] = [25.0, 20.0, 15.0, 10.0, 5.0, 2.5, 1.25];

/// What the empty bar weighs.
pub const BAR_KG: f32 = 20.0;

/// The same in a gym with pounds.
pub const PLATES_LB: [f32; 6] = [45.0, 35.0, 25.0, 10.0, 5.0, 2.5];
pub const BAR_LB: f32 = 45.0;

/// The ramp's steps after the bar: share of the working weight, and reps.
const STEPS: [(f32, u8); 3] = [(0.5, 5), (0.7, 3), (0.85, 2)];

/// The plates on each side for `weight` on a bar of `bar`, heaviest first:
/// none for the bar alone, and None when `weight` is lighter than the bar or
/// the plates can't make it. Here and below, every weight is in the unit of
/// the bar and the plates.
pub fn per_side(weight: f32, bar: f32, plates: &[f32]) -> Option<Vec<f32>> {
    let mut side = (weight - bar) / 2.0;
    if side < -1e-3 {
        return None;
    }
    let mut out = Vec::new();
    for &p in plates {
        while side + 1e-3 >= p {
            out.push(p);
            side -= p;
        }
    }
    (side.abs() < 1e-3).then_some(out)
}

/// The most a ramp step weighs, as a share of the working weight.
const HEAVIEST_STEP: f32 = 0.9;

/// The biggest jump from one weight of a ramp to the next, as a share of the
/// working weight, where the plates allow it.
const JUMP: f32 = 0.35;

/// Ramp sets before `work`, as (weight, reps): the bar × 8, then about
/// 50% × 5, 70% × 3 and 85% × 2. Each step is the working weight's plates
/// up to some point, so going up only adds plates; a step the plates can't
/// make apart from the others, or only at over 90%, is left out. Empty for the bar alone, or for
/// a weight the plates can't make.
pub fn ramp(work: f32, bar: f32, plates: &[f32]) -> Vec<(f32, u8)> {
    let Some(stack) = stack(work, bar, plates).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let mut out = vec![(bar, 8)];
    out.extend(steps(&stack, work, bar).1);
    out
}

/// The plates on each side at `weight` on the way up to `work`: the ramp's
/// own, or the heaviest first for a weight that isn't on it.
pub fn on_the_way(weight: f32, work: f32, bar: f32, plates: &[f32]) -> Option<Vec<f32>> {
    let mut side = stack(work, bar, plates).unwrap_or_default();
    while loaded(&side, bar) > weight + 1e-3 && side.pop().is_some() {}
    if (loaded(&side, bar) - weight).abs() < 1e-3 {
        Some(side)
    } else {
        per_side(weight, bar, plates)
    }
}

/// What the bar weighs with `side` on each side.
fn loaded(side: &[f32], bar: f32) -> f32 {
    bar + 2.0 * side.iter().sum::<f32>()
}

/// One way to load the working weight, and how well it ramps.
struct Way {
    side: Vec<f32>,
    /// How far its biggest jump is over `JUMP`; 0 within it.
    over: f32,
    /// How far its steps are from their shares.
    miss: f32,
    /// It has a step between the bar and the working weight.
    steps: bool,
}

/// The plates on each side for `work` that ramp best, in the order they
/// go on: no big jumps, then the fewest plates, then the steps nearest their
/// shares. At most 2 more plates than the heaviest-first load. When that
/// would go from the bar straight to a big jump, the smallest jump wins:
/// 25 + 10 + 10 a side for 135 lb, not one 45.
fn stack(work: f32, bar: f32, plates: &[f32]) -> Option<Vec<f32>> {
    let fewest = per_side(work, bar, plates)?.len();
    let ways: Vec<Way> = ways((work - bar) / 2.0, plates, fewest + 2)
        .into_iter()
        .map(|side| {
            let (miss, steps) = steps(&side, work, bar);
            let mut last = bar;
            let mut jump: f32 = 0.0;
            for w in steps.iter().map(|s| s.0).chain([work]) {
                jump = jump.max(w - last);
                last = w;
            }
            Way {
                side,
                over: (jump - JUMP * work).max(0.0),
                miss,
                steps: !steps.is_empty(),
            }
        })
        .collect();
    let simplest = |a: &&Way, b: &&Way| {
        a.side
            .len()
            .cmp(&b.side.len())
            .then(a.miss.total_cmp(&b.miss))
    };
    let mut best = ways
        .iter()
        .min_by(|a, b| (a.over > 0.0).cmp(&(b.over > 0.0)).then(simplest(a, b)))?;
    if best.over > 0.0 && !best.steps {
        best = ways
            .iter()
            .min_by(|a, b| a.over.total_cmp(&b.over).then(simplest(a, b)))?;
    }
    Some(best.side.clone())
}

/// Every way to make `side` from at most `most` plates, heaviest first.
fn ways(side: f32, plates: &[f32], most: usize) -> Vec<Vec<f32>> {
    if side < 1e-3 {
        return vec![Vec::new()];
    }
    if most == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, &p) in plates
        .iter()
        .enumerate()
        .filter(|(_, p)| **p <= side + 1e-3)
    {
        for rest in ways(side - p, &plates[i..], most - 1) {
            out.push([vec![p], rest].concat());
        }
    }
    out
}

/// The ramp steps that `side`'s plates make on the way to `work`, with
/// their total miss first.
fn steps(side: &[f32], work: f32, bar: f32) -> (f32, Vec<(f32, u8)>) {
    let loads: Vec<f32> = (1..side.len())
        .map(|k| loaded(&side[..k], bar))
        .filter(|w| *w <= HEAVIEST_STEP * work)
        .collect();
    best(&loads, &STEPS, work)
}

/// The loads for `steps`, each heavier than the last: as many steps as the
/// loads allow, then the least total miss of their shares, given first.
fn best(loads: &[f32], steps: &[(f32, u8)], work: f32) -> (f32, Vec<(f32, u8)>) {
    let Some((&(share, reps), rest)) = steps.split_first() else {
        return (0.0, Vec::new());
    };
    let mut pick = best(loads, rest, work);
    for (i, &w) in loads.iter().enumerate() {
        let (miss, after) = best(&loads[i + 1..], rest, work);
        let miss = miss + (w / work - share).abs();
        let steps = after.len() + 1;
        if steps > pick.1.len() || (steps == pick.1.len() && miss < pick.0) {
            pick = (miss, [vec![(w, reps)], after].concat());
        }
    }
    pick
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_side_loads_the_heaviest_plates_first() {
        assert_eq!(
            per_side(102.5, BAR_KG, &PLATES_KG),
            Some(vec![25.0, 15.0, 1.25])
        );
        assert_eq!(per_side(60.0, BAR_KG, &PLATES_KG), Some(vec![20.0]));
        assert_eq!(per_side(BAR_KG, BAR_KG, &PLATES_KG), Some(vec![]));
        assert_eq!(
            per_side(102.5, BAR_KG, &[20.0, 10.0, 5.0, 2.5, 1.25]),
            Some(vec![20.0, 20.0, 1.25])
        );
        // Lighter than the bar, or not something the plates make.
        assert_eq!(per_side(10.0, BAR_KG, &PLATES_KG), None);
        assert_eq!(per_side(71.0, BAR_KG, &PLATES_KG), None);
    }

    #[test]
    fn a_ramp_is_the_bar_then_about_50_70_and_85_percent() {
        // 20 + 20 + 20 a side: 60 kg is 43%, 100 kg is 71%.
        assert_eq!(
            ramp(140.0, BAR_KG, &PLATES_KG),
            [(20.0, 8), (60.0, 5), (100.0, 3)]
        );
        // 15 + 15 + 10 a side, not 25 + 15, whose one step is 70 kg.
        assert_eq!(
            ramp(100.0, BAR_KG, &PLATES_KG),
            [(20.0, 8), (50.0, 5), (80.0, 2)]
        );
        // 10 + 10 + 5 + 2.5 + 1.25 a side: the steps past 60 kg are over 90%.
        assert_eq!(
            ramp(77.5, BAR_KG, &PLATES_KG),
            [(20.0, 8), (40.0, 5), (60.0, 3)]
        );
        assert_eq!(ramp(60.0, BAR_KG, &PLATES_KG), [(20.0, 8), (40.0, 3)]);
        // The bar is 89% already.
        assert_eq!(ramp(22.5, BAR_KG, &PLATES_KG), [(20.0, 8)]);
        // No ramp for the bar alone, no weight yet, or a weight the plates can't make.
        assert!(ramp(BAR_KG, BAR_KG, &PLATES_KG).is_empty());
        assert!(ramp(0.0, BAR_KG, &PLATES_KG).is_empty());
        assert!(ramp(71.0, BAR_KG, &PLATES_KG).is_empty());
    }

    #[test]
    fn a_ramp_only_adds_plates_in_even_steps_that_stay_light() {
        for plates in [&PLATES_KG[..], &[20.0, 10.0, 5.0, 2.5, 1.25]] {
            let mut kg = 22.5;
            while kg <= 250.0 {
                let work = on_the_way(kg, kg, BAR_KG, plates).unwrap();
                assert!(work.len() <= per_side(kg, BAR_KG, plates).unwrap().len() + 2);
                let mut last = 0.0;
                for (step, _) in ramp(kg, BAR_KG, plates) {
                    let side = on_the_way(step, kg, BAR_KG, plates).unwrap();
                    assert_eq!(side, work[..side.len()], "{step} kg before {kg} kg");
                    assert!(step > last && step < kg, "{step} kg before {kg} kg");
                    assert!(
                        step <= BAR_KG || step <= 0.9 * kg,
                        "{step} kg before {kg} kg"
                    );
                    assert!(
                        last == 0.0 || step - last <= 0.5 * kg,
                        "{last} to {step} kg"
                    );
                    last = step;
                }
                assert!(kg - last <= 0.5 * kg, "{last} to {kg} kg");
                kg += 2.5;
            }
        }
    }

    #[test]
    fn a_weight_off_the_ramp_loads_the_heaviest_plates_first() {
        assert_eq!(
            on_the_way(60.0, 77.5, BAR_KG, &PLATES_KG),
            Some(vec![10.0, 10.0])
        );
        assert_eq!(on_the_way(BAR_KG, 77.5, BAR_KG, &PLATES_KG), Some(vec![]));
        assert_eq!(
            on_the_way(65.0, 77.5, BAR_KG, &PLATES_KG),
            per_side(65.0, BAR_KG, &PLATES_KG)
        );
        assert_eq!(on_the_way(71.0, 77.5, BAR_KG, &PLATES_KG), None);
    }

    fn pounds(work: f32) -> Vec<(f32, u8)> {
        ramp(work, BAR_LB, &PLATES_LB)
    }

    #[test]
    fn every_5_lb_step_can_be_loaded() {
        for i in 9..=200 {
            let w = i as f32 * 5.0;
            assert!(per_side(w, BAR_LB, &PLATES_LB).is_some(), "{w} lb");
        }
    }

    #[test]
    fn pound_ramps() {
        // No plates keep every jump under 35%: 25 + 10 + 10 has the smallest.
        assert_eq!(pounds(135.0), [(45.0, 8), (95.0, 3), (115.0, 2)]);
        assert_eq!(
            on_the_way(135.0, 135.0, BAR_LB, &PLATES_LB),
            Some(vec![25.0, 10.0, 10.0])
        );
        assert_eq!(pounds(225.0), [(45.0, 8), (115.0, 5), (185.0, 2)]);
        assert_eq!(pounds(315.0), [(45.0, 8), (135.0, 5), (225.0, 3)]);
    }

    #[test]
    fn a_pound_ramp_has_a_step_whenever_the_plates_allow() {
        for i in 19..=88 {
            let w = i as f32 * 5.0;
            assert!(pounds(w).len() >= 2, "{w} lb: {:?}", pounds(w));
        }
    }

    #[test]
    fn kilogram_ramps_stay_as_they_were() {
        let now: String = (8..=140)
            .map(|i| i as f32 * 2.5)
            .map(|kg| format!("{kg}: {:?}\n", ramp(kg, BAR_KG, &PLATES_KG)))
            .collect();
        assert_eq!(now, include_str!("testdata/kg_ramps.txt"));
    }
}
