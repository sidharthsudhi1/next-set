//! Plate maths for barbell lifts: what goes on each side of the bar, and
//! ramp sets that only ever add plates on the way to the working weight.

/// The plates in the gym, heaviest first.
pub const PLATES_KG: [f32; 7] = [25.0, 20.0, 15.0, 10.0, 5.0, 2.5, 1.25];

/// What the empty bar weighs.
pub const BAR_KG: f32 = 20.0;

/// The ramp's steps after the bar: share of the working weight, and reps.
const STEPS: [(f32, u8); 3] = [(0.5, 5), (0.7, 3), (0.85, 2)];

/// The plates on each side for `kg` on the bar, heaviest first: none for the
/// bar alone, and None when `kg` is lighter than the bar or the plates can't
/// make it.
pub fn per_side(kg: f32, plates: &[f32]) -> Option<Vec<f32>> {
    let mut side = (kg - BAR_KG) / 2.0;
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

/// Ramp sets before `work_kg`, as (kg, reps): the bar × 8, then about
/// 50% × 5, 70% × 3 and 85% × 2. Each step is the working weight's plates
/// up to some point, so going up only adds plates; a step the plates can't
/// make apart from the others is left out. Empty for the bar alone, or for
/// a weight the plates can't make.
pub fn ramp(work_kg: f32, plates: &[f32]) -> Vec<(f32, u8)> {
    let Some(stack) = per_side(work_kg, plates).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    // Every load on the way: the bar and the first k plates a side.
    let loads: Vec<f32> = (1..stack.len())
        .map(|k| BAR_KG + 2.0 * stack[..k].iter().sum::<f32>())
        .collect();
    let mut out = vec![(BAR_KG, 8)];
    out.extend(best(&loads, &STEPS, work_kg).1);
    out
}

/// The loads for `steps`, each heavier than the last: as many steps as the
/// loads allow, then the least total miss of their shares, given first.
fn best(loads: &[f32], steps: &[(f32, u8)], work_kg: f32) -> (f32, Vec<(f32, u8)>) {
    let Some((&(share, reps), rest)) = steps.split_first() else {
        return (0.0, Vec::new());
    };
    let mut pick = best(loads, rest, work_kg);
    for (i, &kg) in loads.iter().enumerate() {
        let (miss, after) = best(&loads[i + 1..], rest, work_kg);
        let miss = miss + (kg / work_kg - share).abs();
        let steps = after.len() + 1;
        if steps > pick.1.len() || (steps == pick.1.len() && miss < pick.0) {
            pick = (miss, [vec![(kg, reps)], after].concat());
        }
    }
    pick
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_side_loads_the_heaviest_plates_first() {
        assert_eq!(per_side(102.5, &PLATES_KG), Some(vec![25.0, 15.0, 1.25]));
        assert_eq!(per_side(60.0, &PLATES_KG), Some(vec![20.0]));
        assert_eq!(per_side(BAR_KG, &PLATES_KG), Some(vec![]));
        assert_eq!(
            per_side(102.5, &[20.0, 10.0, 5.0, 2.5, 1.25]),
            Some(vec![20.0, 20.0, 1.25])
        );
        // Lighter than the bar, or not something the plates make.
        assert_eq!(per_side(10.0, &PLATES_KG), None);
        assert_eq!(per_side(71.0, &PLATES_KG), None);
    }

    #[test]
    fn a_ramp_is_the_bar_then_about_50_70_and_85_percent() {
        // 25 + 25 + 10 a side: 70 kg is 50%, 120 kg is 86%, nothing near 70%.
        assert_eq!(ramp(140.0, &PLATES_KG), [(20.0, 8), (70.0, 5), (120.0, 2)]);
        // 25 + 25 + 25 + 5 a side: 39%, 67% and 94%.
        assert_eq!(
            ramp(180.0, &PLATES_KG),
            [(20.0, 8), (70.0, 5), (120.0, 3), (170.0, 2)]
        );
        // 25 + 15 a side: the one step between is 70%.
        assert_eq!(ramp(100.0, &PLATES_KG), [(20.0, 8), (70.0, 3)]);
        // One plate a side: the bar alone.
        assert_eq!(ramp(60.0, &PLATES_KG), [(20.0, 8)]);
        assert_eq!(ramp(22.5, &PLATES_KG), [(20.0, 8)]);
        // No ramp for the bar alone, no weight yet, or a weight the plates can't make.
        assert!(ramp(BAR_KG, &PLATES_KG).is_empty());
        assert!(ramp(0.0, &PLATES_KG).is_empty());
        assert!(ramp(71.0, &PLATES_KG).is_empty());
    }

    #[test]
    fn a_ramp_only_adds_plates() {
        for plates in [&PLATES_KG[..], &[20.0, 10.0, 5.0, 2.5, 1.25]] {
            let mut kg = 22.5;
            while kg <= 250.0 {
                let work = per_side(kg, plates).unwrap();
                let mut last = 0.0;
                for (step, _) in ramp(kg, plates) {
                    assert!(step > last && step < kg, "{step} kg before {kg} kg");
                    let side = per_side(step, plates).unwrap();
                    assert_eq!(side, work[..side.len()], "{step} kg before {kg} kg");
                    last = step;
                }
                kg += 2.5;
            }
        }
    }
}
