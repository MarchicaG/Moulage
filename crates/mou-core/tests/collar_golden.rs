//! How near the neck a neckline must be to take a shirt collar (M10, `docs/plans/M10-colletto.md`):
//! the table of the golden garments, measured on the neutral body **before** the rule was written, and
//! the same neckline opened and closed around the neck, which the rule has to tell apart.
//!
//! | garment | long, mm | base of the neck | away, mean | at the most |
//! | --- | --- | --- | --- | --- |
//! | necklines without ease (3) and with 5 mm (6) | 377.6–377.9 | 379.3 | 0.4 | 1.4–1.5 |
//! | necklines with 10 mm | 378.7 | 379.3 | 0.5 | 1.6 |
//! | top of the one-shoulder dress | 754.8 | 379.3 | 91.5 | 167.4 |
//! | armholes | 354.4–355.0 | 379.3 | 143.0 | 163.4 |
//! | waists | 653.0 | 379.3 | 314.0 | 317.0 |
//!
//! `wide` from 20 mm on the average or 35 at one point, and `tight` from 8 mm less than the base, are
//! far from both.

#[path = "common/collared.rs"]
#[allow(dead_code, reason = "shared by the tests of the collars")]
mod collared;

use collared::{NECK, NECKED, chip, load, load_plain, on_the_neck, open_neck, view};
use mou_core::scene::collars::{TIGHT_MM, WIDE_MEAN_MM, WIDE_MOST_MM};
use mou_core::{CollarProblem, CurveId};

#[test]
fn the_necklines_of_the_golden_garments_are_on_the_neck() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut necked = 0;
    for dir in std::fs::read_dir(root).expect("the golden garments") {
        let dir = dir.expect("a directory").path();
        if !dir.join("project.json").exists() {
            continue;
        }
        let name = dir
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        let mut engine = load_plain(&name, 44);
        let has = NECKED.contains(&name.as_str());
        let offered = view(&engine).collarable.clone();
        assert_eq!(offered, if has { vec![NECK] } else { Vec::new() }, "{name}");
        // The chip answers there and on no other line.
        for curve in engine.document().lines.curve_ids().to_vec() {
            let own = chip(&mut engine, curve);
            assert_eq!(own.is_some(), has && curve == NECK, "{name} {curve:?}");
            let far = [CollarProblem::Wide, CollarProblem::Tight];
            let far = own.and_then(|c| c.problem).filter(|p| far.contains(p));
            assert_eq!(far, None, "{name}");
        }
        if !has {
            continue;
        }
        necked += 1;
        let [long, base, mean, most] = on_the_neck(&engine);
        println!("{name}: {long:.1} of {base:.1}, away {mean:.1}, {most:.1}");
        assert!((base - 379.3).abs() < 0.1, "{name}: {base}");
        assert!((377.5..378.8).contains(&long), "{name}: {long}");
        assert!(mean < 0.55 && most < 1.65, "{name}: {mean} {most}");
    }
    assert_eq!(necked, NECKED.len());
}

/// The same answer at every size, on both sides of the two limits.
#[test]
fn a_neckline_away_from_the_neck_is_wide_and_one_up_on_it_tight() {
    let mut seen = Vec::new();
    for degrees in [-1.4, 0.0, 3.0, 6.0, 10.0, 12.0, 15.0] {
        let mut engine = load("camicetta", 44);
        open_neck(&mut engine, degrees);
        let [long, base, mean, most] = on_the_neck(&engine);
        let want = if long < base - TIGHT_MM {
            Some(CollarProblem::Tight)
        } else if mean > WIDE_MEAN_MM || most > WIDE_MOST_MM {
            Some(CollarProblem::Wide)
        } else {
            None
        };
        println!("{degrees}: {long:.1} of {base:.1}, away {mean:.1}, {most:.1}: {want:?}");
        for size in [38, 44, 54] {
            collared::resize(&mut engine, size);
            let own = chip(&mut engine, CurveId(0)).expect("a neckline");
            assert_eq!(own.problem, want, "{degrees} at {size}");
        }
        seen.push(want);
    }
    for want in [Some(CollarProblem::Tight), Some(CollarProblem::Wide), None] {
        assert!(seen.contains(&want), "{want:?} in {seen:?}");
    }
}
