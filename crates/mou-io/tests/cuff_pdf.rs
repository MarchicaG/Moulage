//! The cuff in the PDF (M10), in Italian, on a shirt made by hand: `collar_common`.

mod collar_common;

use collar_common::{Make, SHIRT, at_every_size, count, in_order, nested, print, shirt, told};
use mou_io::lang::Lang;
use mou_io::pdf::CuffRefusal;
use mou_pattern::sheet::Paper;

const IT: Lang = Lang::It;
const EN: Lang = Lang::En;

#[test]
fn a_cuff_that_opens() {
    let (pages, _) = print(&shirt(SHIRT), Paper::A0, IT, "camicia_44_a0_it.pdf");
    let (cover, sheets) = told(&pages);
    in_order(
        &cover,
        &[
            "Polsino: tagliare 2: uno in specchio + 2 in tela adesiva",
            "2 sui polsini",
            "Polsino F: finito \u{E8} alto 6 cm e lungo 24 cm",
            "6 cm pi\u{F9} lunga",
            "la cucitura E della manica resta aperta negli ultimi 8 cm",
            "I bottoni dei due polsini sono contati in",
            "Cuci E con E. Cuci solo fino ai cerchietti dell'apertura del polsino, a 8 cm",
            "Prepara i polsini",
            "In fondo alla manica stira aperti i margini della cucitura E",
            "Cuci F con F: con la manica sul dritto appoggia il polsino",
            "\u{AB}bordo dell'apertura\u{BB}, e i 2 cm di sormonta restano fuori",
            "Piega il polsino in due",
            "All'interno della manica",
            "Chiudi il polsino: la sormonta va sotto",
            "asola lunga 15 mm",
            "Fai l'orlo",
            "Polsino con Manica: 220,0 mm + 20,0 mm di sormonta",
        ],
    );
    assert!(!cover.contains("inturin"), "{cover}");
    // One on each side of the seam.
    let circles = sheets.matches("apertura del polsino 8 cm").count();
    assert_eq!(circles, 2, "{sheets}");
    assert_eq!(count(&sheets, "F"), 2, "{sheets}");
    for said in ["bordo dell'apertura", "sormonta 2 cm", "piega"] {
        assert!(sheets.contains(said), "{said:?} not in {sheets}");
    }
}

/// Of a sleeve in two pieces the step names the one the end of the cuff is level with.
#[test]
fn the_front_edge_of_the_opening_has_a_name() {
    for (lang, front, said) in [
        (
            IT,
            Some(2),
            "davanti dell'apertura, quello del pezzo \u{AB}Manica\u{BB}, e sporge",
        ),
        (
            EN,
            Some(2),
            "front edge of the opening, the one on the piece \u{201C}Sleeve\u{201D}, and only",
        ),
        (IT, None, "davanti dell'apertura, e sporge"),
        (EN, None, "front edge of the opening, and only"),
    ] {
        let (pages, _) = print(
            &shirt(Make { front, ..SHIRT }),
            Paper::A0,
            lang,
            "camicia_44_a0_davanti.pdf",
        );
        let (cover, _) = told(&pages);
        assert!(cover.contains(said), "{said}: {cover}");
    }
}

#[test]
fn a_cuff_the_hand_passes_is_a_ring() {
    let s = shirt(Make {
        open: false,
        ..SHIRT
    });
    let (pages, _) = print(&s, Paper::A0, IT, "camicia_polsino_chiuso_a0_it.pdf");
    let (cover, sheets) = told(&pages);
    in_order(
        &cover,
        &[
            "7 bottoni da 12 mm: 6 sul centro davanti e 1 sul colletto.",
            "ad anello",
            "Chiudi il polsino ad anello",
        ],
    );
    for said in ["cerchietti dell'apertura", "Chiudi il polsino: la sormonta"] {
        assert!(!cover.contains(said), "{said:?} in {cover}");
    }
    assert!(!sheets.contains("apertura"), "{sheets}");
}

/// The hand passes at the larger sizes only.
#[test]
fn a_cuff_that_opens_at_some_sizes_says_which() {
    let shirts = at_every_size(|make| Make {
        open: make.size < 48,
        ..make
    });
    let (pages, _) = nested(&shirts, Paper::A0, IT, "camicia_polsino_misto_a0_it.pdf");
    let (cover, _) = told(&pages);
    let (small, large) = ("aglie 38, 40, 42, 44 e 46: ", "aglie 48, 50, 52 e 54: ");
    in_order(
        &cover,
        &[
            "Cuci E con E.",
            &format!("{small}cuci solo fino ai cerchietti"),
            &format!("{small}in fondo alla manica"),
            &format!("{large}chiudi il polsino ad anello"),
            &format!("{small}chiudi il polsino: la sormonta"),
        ],
    );
}

#[test]
fn a_cuff_that_is_refused_says_why() {
    for (lang, said, why) in [
        (
            IT,
            "manca il polsino che avevi chiesto",
            "allarga il fondo della manica.",
        ),
        (
            Lang::En,
            "The hand does not go through",
            "widen the end of the sleeve.",
        ),
    ] {
        let mut s = shirt(Make {
            cuff: false,
            ..SHIRT
        });
        s.bands.refused_cuffs.push((9, CuffRefusal::NoSeam));
        let file = format!("camicia_polsino_rifiutato_a0_{}.pdf", lang.code());
        let (pages, _) = print(&s, Paper::A0, lang, &file);
        let (cover, _) = told(&pages);
        in_order(&cover, &[said, why]);
        for step in ["Prepara i polsini", "Prepare the cuffs"] {
            assert!(!cover.contains(step), "{cover}");
        }
    }
}
