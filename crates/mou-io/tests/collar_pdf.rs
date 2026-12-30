//! The shirt collar in the PDF (M10), in Italian, on a shirt made by hand: `collar_common`.
//!
//! With `MOU_COLLAR_OUT` the prints are written there, to be looked at.

mod collar_common;

use collar_common::{Make, SHIRT, at_every_size, count, in_order, nested, print, shirt, told};
use mou_io::lang::Lang;
use mou_io::pdf::{CollarRefusal, Collars};
use mou_pattern::sheet::Paper;

const IT: Lang = Lang::It;

/// The first words of the steps from the facing to the last.
const STEPS: [&str; 10] = [
    "\u{AB}si prende nel colletto\u{BB} cuci la paramontura dei bottoni allo scollo",
    "Prepara il colletto: stira la tela adesiva sul rovescio di un listino e di un colletto",
    "Fai il colletto: appoggia i due colletti dritto contro dritto",
    "Il bordo I resta aperto",
    "Cuci il colletto tra i due listini, I con I",
    "Rifila a 5 mm i margini",
    "Cuci il listino con la tela allo scollo, H con H",
    "All'interno appoggia il bordo stirato dell'altro listino sulla cucitura H",
    "Fanne una anche sul listino del colletto, dallo stesso lato",
    "Allo stesso modo cuci quello del colletto",
];

#[test]
fn the_two_pieces_say_what_they_are() {
    for (paper, file) in [(Paper::A4Tiled, "a4"), (Paper::A0, "a0")] {
        for size in [44, 54] {
            let s = shirt(Make { size, ..SHIRT });
            let (pages, _) = print(&s, paper, IT, &format!("camicia_{size}_{file}_it.pdf"));
            let (_, sheets) = told(&pages);
            for said in [
                "Listino",
                "Colletto",
                "Tagliare 2 sulla piega",
                "+ 1 in tela adesiva",
                "il colletto finisce qui: centro davanti",
                "asola: a destra di chi indossa",
                "bottone: a sinistra",
                "si prende nel colletto",
            ] {
                assert!(sheets.contains(said), "{said:?} not in {sheets}");
            }
            if paper == Paper::A0 {
                // The neckline is on the front, on the back and on the stand; the other seam on
                // the two pieces.
                assert_eq!(
                    [count(&sheets, "H"), count(&sheets, "I")],
                    [3, 2],
                    "{sheets}"
                );
                // The seam of the shoulder: on both edges of the stand and on the collar.
                assert_eq!(sheets.matches("cucitura A").count(), 3, "{sheets}");
                assert_eq!(sheets.matches("centro dietro").count(), 2, "{sheets}");
            }
        }
    }
}

#[test]
fn the_cover_tells_how_to_sew_it() {
    let (pages, _) = print(&shirt(SHIRT), Paper::A4Tiled, IT, "camicia_44_a4_it.pdf");
    let (cover, _) = told(&pages);
    in_order(
        &cover,
        &[
            "Listino: tagliare 2 sulla piega + 1 in tela adesiva",
            "Colletto: tagliare 2 sulla piega + 1 in tela adesiva",
            "cm di tela adesiva alta 90 cm",
            "Ti servono 9 bottoni da 12 mm: 6 sul centro davanti, 1 sul colletto e 2 sui polsini.",
            "dalla cucitura del colletto",
            "Lettera H: lo scollo e il listino. Lettera I: il listino e il colletto.",
            "il colletto 4,5 cm al centro dietro",
            "lo scollo misura 42,6 cm",
        ],
    );
    in_order(&cover, &STEPS);
    // After the sleeves, before the hem.
    in_order(&cover, &["Cuci D con D", STEPS[1], "Fai l'orlo", STEPS[8]]);
    in_order(
        &cover,
        &[
            "Listino con Davanti e Dietro: 426,2 mm + 15,0 mm a ogni estremit\u{E0}",
            "Colletto con listino: ",
        ],
    );
    assert!(!cover.contains("gancetto"), "{cover}");
}

#[test]
fn without_a_lap_the_ends_meet_and_have_a_hook() {
    let s = shirt(Make { lap: 0.0, ..SHIRT });
    let (pages, _) = print(&s, Paper::A0, IT, "camicia_a_filo_a0_it.pdf");
    let (cover, sheets) = told(&pages);
    in_order(
        &cover,
        &[
            "I due capi si toccano al centro davanti",
            "gancetto",
            "Cuci il gancetto",
        ],
    );
    for said in ["sul listino del colletto", "finisce qui"] {
        assert!(!cover.contains(said), "{said:?} in {cover}");
    }
    for said in ["asola", "finisce qui"] {
        assert!(!sheets.contains(said), "{said:?} in {sheets}");
    }
}

#[test]
fn a_collar_that_is_refused_says_why_and_has_no_step() {
    let s = shirt(Make {
        refused: Some(CollarRefusal::Wide),
        ..SHIRT
    });
    let (pages, _) = print(&s, Paper::A0, IT, "camicia_rifiutato_a0_it.pdf");
    let (cover, sheets) = told(&pages);
    assert!(
        cover.contains("Attenzione: manca il colletto che avevi chiesto."),
        "{cover}"
    );
    assert!(cover.contains("8 bottoni"), "{cover}");
    for said in ["Prepara il colletto", "sul listino", "scollo e il listino"] {
        assert!(!cover.contains(said), "{said:?} in {cover}");
    }
    assert!(!sheets.contains("Listino"), "{sheets}");
}

#[test]
fn every_size_has_its_own_fold() {
    let shirts = at_every_size(|make| make);
    let (pages, _) = nested(&shirts, Paper::A0, IT, "camicia_38-54_a0_it.pdf");
    let (cover, sheets) = told(&pages);
    in_order(
        &cover,
        &[
            "43,1 cm per la 54",
            "41,2 cm per la 38",
            "ogni taglia ha la sua linea della piega",
            "la prima dopo il suo numero",
        ],
    );
    in_order(&cover, &STEPS);
    assert_eq!(sheets.matches("della tua taglia").count(), 2, "{sheets}");
    let _ = nested(&shirts, Paper::A4Tiled, IT, "camicia_38-54_a4_it.pdf");
}

/// The letters of the collar are the same at every size, after those of all the others, whatever each
/// size gave it by itself.
#[test]
fn the_letters_are_the_same_at_every_size() {
    let mut shirts = at_every_size(|make| make);
    let as_they_are = nested(&shirts, Paper::A0, IT, "camicia_lettere_a0_it.pdf").1;
    for collar in &mut shirts[8].collars.collars {
        collar.labels = [5, 6];
    }
    let moved = nested(&shirts, Paper::A0, IT, "camicia_lettere_a0_it.pdf").1;
    assert!(as_they_are == moved, "the smallest size has other letters");
}

/// A size without a collar has its pieces without an outline.
#[test]
fn a_collar_that_only_some_sizes_have_says_which() {
    let mut shirts = at_every_size(|make| make);
    for collar in &mut shirts[8].collars.collars {
        collar.refused = Some(CollarRefusal::Tight);
    }
    shirts[8].empty_collar();
    let (pages, _) = nested(&shirts, Paper::A0, IT, "camicia_non_tutte_a0_it.pdf");
    let (cover, sheets) = told(&pages);
    let on = "aglie 40, 42, 44, 46, 48, 50, 52 e 54";
    in_order(
        &cover,
        &[
            "Attenzione: alla taglia 38 manca il colletto che avevi chiesto.",
            &format!("T{on}: prepara il colletto"),
        ],
    );
    assert!(sheets.contains("Listino"), "{sheets}");
}

/// Of a shirt with no collar and no cuff nothing is said of either.
#[test]
fn without_them_nothing_is_said() {
    let s = shirt(Make {
        collar: false,
        cuff: false,
        ..SHIRT
    });
    assert_eq!(s.collars, Collars::NONE);
    let (pages, _) = print(&s, Paper::A0, IT, "camicia_senza_a0_it.pdf");
    let pages = pages.join(" ");
    for said in ["ollett", "istino", "olsin", "cerchietti dell"] {
        assert!(!pages.contains(said), "{said:?} in {pages}");
    }
    assert!(pages.contains("Ti servono 6 bottoni da 12 mm."), "{pages}");
}
