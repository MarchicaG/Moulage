//! The shirt collar and the cuff in the PDF (M10), in English: see `collar_pdf` and `cuff_pdf`.

mod collar_common;

use collar_common::{Make, SHIRT, at_every_size, count, in_order, nested, print, shirt, told};
use mou_io::lang::Lang;
use mou_pattern::sheet::Paper;

const EN: Lang = Lang::En;

const STEPS: [&str; 19] = [
    "Sew E to E. Sew only as far as the circles of the cuff opening, 8 cm from the end",
    "\u{201C}caught in the collar\u{201D}, sew the button facing to the neckline",
    "Prepare the collar: press the fusible interfacing onto the wrong side of one stand",
    "Make the collar: lay the two collar pieces right sides together",
    "Sew the collar between the two stands, I to I",
    "\u{201C}collar ends here\u{201D}",
    "stop 1 cm from the bottom of the stand",
    "Trim the seam allowances",
    "Sew the stand with the interfacing to the neckline, H to H",
    "On the inside, lay the pressed edge of the other stand over seam H",
    "Prepare the cuffs",
    "At the end of the sleeve, press the seam allowances of seam E open",
    "Sew F to F: with the sleeve right side out, lay the cuff round its end",
    "\u{201C}edge of the opening\u{201D}",
    "Fold the cuff in half",
    "On the inside of the sleeve, lay the pressed edge over seam F",
    "Close the cuff",
    "Sew the hem",
    "Make one on the stand of the collar too",
];

#[test]
fn a_shirt_is_told_and_sewn_in_english() {
    for (paper, file) in [(Paper::A4Tiled, "a4"), (Paper::A0, "a0")] {
        for size in [44, 54] {
            let s = shirt(Make { size, ..SHIRT });
            let (pages, _) = print(&s, paper, EN, &format!("shirt_{size}_{file}_en.pdf"));
            let (cover, sheets) = told(&pages);
            in_order(
                &cover,
                &[
                    "Collar stand: cut 2 on the fold + 1 in fusible interfacing",
                    "Collar: cut 2 on the fold + 1 in fusible interfacing",
                    "Cuff: cut 1 pair (2 mirrored) + 2 in fusible interfacing",
                    "You need 9 buttons, 12 mm across: 6 on the centre front, 1 on the collar and 2 on \
                     the cuffs.",
                    "Letter H: the neckline and the stand. Letter I: the stand and the collar.",
                    "Cuff F: its finished width is 6 cm",
                ],
            );
            in_order(&cover, &STEPS);
            in_order(
                &cover,
                &[
                    "Cuff to Sleeve: ",
                    "Collar stand to Front and Back: ",
                    "Collar to collar stand: ",
                ],
            );
            assert!(!cover.contains("aistband"), "{cover}");
            for said in [
                "Cut 2 on the fold",
                "collar ends here: centre front",
                "buttonhole: wearer's right",
                "button: wearer's left",
                "cuff opening 8 cm",
                "edge of the opening",
                "caught in the collar",
            ] {
                assert!(sheets.contains(said), "{said:?} not in {sheets}");
            }
            if paper == Paper::A0 {
                assert_eq!(
                    [count(&sheets, "H"), count(&sheets, "I")],
                    [3, 2],
                    "{sheets}"
                );
            }
        }
    }
}

#[test]
fn every_size_has_its_own_lines() {
    let shirts = at_every_size(|make| make);
    for (paper, file) in [(Paper::A4Tiled, "a4"), (Paper::A0, "a0")] {
        let (pages, _) = nested(&shirts, paper, EN, &format!("shirt_38-54_{file}_en.pdf"));
        let (cover, sheets) = told(&pages);
        in_order(
            &cover,
            &[
                "42.6 cm for size IT 44",
                "each size has a fold line of its own",
                "is the first after its number",
                "24 cm for size IT 44",
            ],
        );
        in_order(&cover, &STEPS);
        assert!(sheets.contains("your size's line"), "{sheets}");
    }
}
