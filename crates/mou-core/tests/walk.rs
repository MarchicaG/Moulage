//! Garments worked on by chance ([`walk`]): from every golden garment and from an empty project, the
//! steps a person can make, in an order nobody would think of, and after each the rules of any garment.
//!
//! Short here. The long one, as many walks as `MOU_WALKS` says (from the seed `MOU_WALK_SEED`, on the
//! garment `MOU_WALK_ON` alone if it is given), reduces every fault to its shortest sequence and prints it:
//! `MOU_WALKS=2000 cargo test --release -p mou-core --test walk -- --nocapture`. `MOU_WALK_STEPS` says how
//! long each is; with `MOU_WALK_SIZES` the sizes that are good are printed one on the other as well.

#[path = "common/walk.rs"]
#[allow(dead_code)]
mod walk;

use std::collections::BTreeMap;

use mou_core::{PatternEdgeKind, RefLineKey};
use walk::{BACK, BODY, FRONT, Fault, Step, Walk, shortest};

const FROM: [Option<&str>; 23] = [
    None,
    Some("abito"),
    Some("abito-chemisier"),
    Some("abito-lungo"),
    Some("abito-monospalla"),
    Some("abito-volant"),
    Some("camicetta"),
    Some("camicia"),
    Some("corpetto"),
    Some("corpetto-manica"),
    Some("corpetto-manica-lunga"),
    Some("corpetto-piega"),
    Some("gonna"),
    Some("gonna-guidata"),
    Some("gonna-piega"),
    Some("gonna-ruota"),
    Some("gonna-volant"),
    Some("pantaloni"),
    Some("pantaloni-patta"),
    Some("tuta"),
    Some("camicia"),
    Some("gonna-elastico"),
    Some("pantaloni-elastico"),
];

/// Splitmix64: the same on every machine.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.roll() % n.max(1) as u64).expect("small")
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> Option<T> {
        (!of.is_empty()).then(|| of[self.below(of.len())])
    }

    /// A whole number in the range.
    fn within(&mut self, from: i32, to: i32) -> f32 {
        let n = self.below(usize::try_from(to - from).expect("a range") + 1);
        #[allow(clippy::cast_precision_loss)]
        let n = n as f32;
        #[allow(clippy::cast_precision_loss)]
        let from = from as f32;
        from + n
    }

    fn often(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

/// A step a person could make on the garment as it is.
#[allow(clippy::too_many_lines)] // One arm for each kind of step.
fn next(walk: &Walk, dice: &mut Dice) -> Option<Step> {
    let v = walk.view();
    let doc = walk.engine.document();
    let edges: Vec<(u32, u32, PatternEdgeKind)> = (v.pieces.iter())
        .flat_map(|p| p.edges.iter().map(|e| (p.id.0, e.curve.0, e.kind)))
        .collect();
    let pieces: Vec<u32> = doc.pieces.ids().iter().map(|p| p.0).collect();
    let lines: Vec<u32> = doc.lines.curves().map(|c| c.id.0).collect();
    let nodes: Vec<u32> = doc.lines.node_ids().iter().map(|n| n.0).collect();
    let open = dice.often(8);
    let few = |dice: &mut Dice| [dice.within(-40, 40), dice.within(-40, 40)];
    // Without a garment there is first one to make.
    let kind = if v.pieces.is_empty() {
        [58, 59, 60, 61, 70, 78, 79, 80, 81, 82, 83, 84, 99][dice.below(13)]
    } else {
        dice.below(100)
    };
    Some(match kind {
        0..=29 => {
            const TAPS: [&str; 14] = [
                "zip", "zip", "fly", "slit", "pocket", "band", "facing", "flounce", "collar",
                "cuff", "bias", "frontZip", "elastic", "elastic",
            ];
            let kind = TAPS[dice.below(TAPS.len())];
            // Where it is likely to be offered, half of the time.
            let own: Vec<u32> = match kind {
                "band" => v.waist.iter().map(|c| c.0).collect(),
                "elastic" => v.waist.iter().chain(&v.cuffable).map(|c| c.0).collect(),
                "facing" => v.faceable.iter().map(|c| c.0).collect(),
                "collar" | "bias" | "frontZip" => v.collarable.iter().map(|c| c.0).collect(),
                "cuff" => v.cuffable.iter().map(|c| c.0).collect(),
                "fly" => v.closures.iter().map(|c| c.curve.0).collect(),
                _ => vec![],
            };
            let liked = dice.one(&own).filter(|_| dice.often(70));
            let (piece, curve, _) = match liked {
                Some(curve) => *edges.iter().find(|e| e.1 == curve)?,
                None => dice.one(&edges)?,
            };
            let on_body = curve != FRONT && curve != BACK && dice.often(20);
            Step::Tap(kind, if on_body { BODY } else { piece }, curve)
        }
        30..=39 => {
            let centres: Vec<_> = edges
                .iter()
                .filter(|e| e.1 == FRONT || e.1 == BACK)
                .copied()
                .collect();
            let (piece, curve, _) = dice.one(&centres)?;
            match dice.below(6) {
                0 => Step::Centre("fold", piece, curve),
                1 => Step::Centre("seam", piece, curve),
                2 => Step::Centre("open", piece, curve),
                k => Step::Buttons([12, 15, 20][k - 3], piece, curve),
            }
        }
        40..=43 => {
            let own: Vec<(&str, u32)> = walk::sewn(v, false)
                .into_iter()
                .filter(|(k, _)| ["band", "cuff", "flounce", "elastic"].contains(k))
                .collect();
            let (kind, curve) = dice.one(&own)?;
            // A cuff is dragged to more than its sleeve has, and let go or not.
            let (most, open) = match kind {
                "cuff" => (40, open || dice.often(20)),
                _ => (16, open),
            };
            Step::Height(kind, curve, f64::from(dice.within(4, most)) * 5.0, open)
        }
        44..=51 => {
            let (piece, curve, _) = dice.one(&edges)?;
            let what = ["hem", "hem", "spread", "spread", "zip", "slit", "margin"][dice.below(7)];
            let far = match what {
                "margin" => 30,
                "hem" => 600,
                _ => 200,
            };
            Step::Drag(
                what,
                piece,
                curve,
                dice.within(-far, far),
                dice.within(-far, far),
                open,
            )
        }
        52 => {
            let (piece, curve, _) = dice.one(&edges)?;
            Step::Margin(piece, curve, f64::from(dice.within(0, 30)))
        }
        53 => Step::Drop(dice.one(&edges)?.1, f64::from(dice.within(0, 700))),
        54 | 55 => {
            let (piece, curve, _) = dice.one(&edges)?;
            Step::Gather(piece, curve)
        }
        56 => {
            let (piece, curve, _) = dice.one(&edges)?;
            Step::Unspread(piece, curve)
        }
        57..=60 => Step::Size(38 + 2 * u32::try_from(dice.below(9)).expect("small")),
        61 => Step::Ease(dice.within(0, 20)),
        62 => Step::Form(if dice.often(50) { 0.0 } else { 1.0 }),
        63 | 64 => Step::Fabric(dice.below(5)),
        65 | 66 => {
            let k = dice.below(8);
            let now = doc.avatar.measurements.get(mou_core::Measurement::ALL[k]);
            Step::Measure(k, now + f64::from(dice.within(-40, 40)), open)
        }
        67 => Step::Mirror,
        68..=72 | 82..=84 if kind < 73 || v.pieces.is_empty() => {
            Step::Trace(dice.below(RefLineKey::ALL.len()))
        }
        73..=76 => Step::Undo,
        77 => Step::Redo,
        78..=81 => {
            let front = dice.often(60);
            let from = [dice.within(330, 570), dice.within(180, 700)];
            if v.pieces.is_empty() && dice.often(70) {
                Step::Zone(front, from)
            } else {
                let by = [dice.within(-150, 150), dice.within(-200, 200)];
                Step::Stroke(front, from, [from[0] + by[0], from[1] + by[1]])
            }
        }
        82..=87 => {
            let [x, y] = few(dice);
            Step::Node(dice.one(&nodes)?, x, y, open)
        }
        88 | 89 => {
            let [x, y] = few(dice);
            Step::Bend(dice.one(&lines)?, x, y)
        }
        90 => Step::Soft(dice.one(&lines)?),
        91 | 92 => Step::DeleteLine(dice.one(&lines)?),
        93 => Step::DeleteNode(dice.one(&nodes)?),
        94 => Step::DeletePiece(dice.one(&pieces)?),
        95 => Step::Pair(dice.one(&pieces)?),
        96 => Step::SewCentres(dice.one(&pieces)?),
        97 => Step::Flounce(dice.one(&edges)?.1),
        98 => Step::Zone(
            dice.often(60),
            [dice.within(330, 570), dice.within(180, 700)],
        ),
        _ => Step::Reopen,
    })
}

/// One walk of `len` steps: the steps made, and the rule broken if one is.
fn wander(from: Option<&str>, seed: u64, len: usize) -> (Vec<Step>, Option<Fault>) {
    let (mut walk, mut dice) = (Walk::new(from), Dice(seed));
    let mut steps = Vec::with_capacity(len);
    while steps.len() < len {
        let Some(step) = next(&walk, &mut dice) else {
            continue;
        };
        steps.push(step);
        if let Err(fault) = walk.step(&step) {
            return (steps, Some(fault));
        }
    }
    let whole = walk.whole();
    (steps, whole.err())
}

fn number(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

#[test]
fn nothing_breaks_by_chance() {
    let on = std::env::var("MOU_WALK_ON").ok();
    let long = number("MOU_WALKS");
    let first = number("MOU_WALK_SEED").unwrap_or(1);
    let len = number("MOU_WALK_STEPS").map_or(30, |n| usize::try_from(n).expect("small"));
    if long.is_some() {
        // Its panics are faults like the others.
        std::panic::set_hook(Box::new(|_| {}));
    }
    let mut found: BTreeMap<String, (u32, String)> = BTreeMap::new();
    let (mut walks, mut made) = (0, 0);
    for k in 0..long.unwrap_or(2 * FROM.len() as u64) {
        let from = FROM[usize::try_from(k).expect("small") % FROM.len()];
        if on
            .as_deref()
            .is_some_and(|on| on != from.unwrap_or("empty"))
        {
            continue;
        }
        let (steps, broken) = wander(from, first + k, len);
        (walks, made) = (walks + 1, made + steps.len());
        let Some(broken) = broken else { continue };
        let of = |f: &Fault| {
            let what: String = f
                .what
                .chars()
                .filter(|c| !c.is_ascii_digit())
                .take(130)
                .collect();
            format!("{} {what}", f.rule)
        };
        if long.is_some() && found.get(&of(&broken)).is_some_and(|f| f.0 >= 3) {
            found.get_mut(&of(&broken)).expect("it").0 += 1;
            continue;
        }
        let (few, fault) = shortest(from, &steps, &broken);
        let said = format!("{} {}\n    {from:?}, &{few:?}", fault.rule, fault.what);
        let own = found.entry(of(&fault)).or_insert((0, said.clone()));
        own.0 += 1;
        if said.len() < own.1.len() {
            own.1 = said;
        }
    }
    println!("{walks} walks, {made} steps");
    let all: Vec<String> = found
        .values()
        .map(|(n, said)| format!("{n} x {said}"))
        .collect();
    println!("{}", all.join("\n"));
    assert!(all.is_empty(), "{} faults\n{}", all.len(), all.join("\n"));
}
