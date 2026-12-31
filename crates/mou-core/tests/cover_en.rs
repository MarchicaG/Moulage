//! The cover of every golden garment in English at size 44 (M9, T2): the sentences a beginner
//! follows, from the test square to the last seam, garment by garment; and in both languages,
//! alone and nested, a cover where no line runs into another or off the page, with the same steps
//! and the same sheets.
//!
//! What the zips, the borders, the facings, the buttons and the pockets say has its own tests:
//! here is only what the cover says of every garment. The names of the pieces are looked up as the
//! PDF does ([`shown_name`]).
//!
//! With `MOU_COVER_OUT` the PDFs of both languages are written there, to be read.

#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::{Command, Engine, GestureId, Lang, Mode, Paper};
use mou_io::lang::shown_name;
use pdf_read::{Page, Written};

/// The pages of a cover are A4, with this margin on the right; mm.
const RIGHT_MM: f64 = 195.0;
const BOTTOM_MM: f64 = 287.0;

struct Garment {
    name: &'static str,
    /// How the pieces are cut, `[…]` the name of a piece as it is stored.
    pieces: &'static [&'static str],
    fabric: &'static str,
    /// The steps the cover says by itself, from the first; those after them are of other modules.
    steps: &'static str,
    /// Some lines of the list of the seams.
    seams: &'static [&'static str],
}

const FOLDED: &str = " Fold it in half lengthwise and lay the pieces on it with the grainline along \
                      the length of the fabric.";
const FOLD_NOTE: &str = "Piece on the fold: fold the fabric in two and lay the fold line of the \
                         piece (dashes and dots) on the fold of the fabric. Cut through both \
                         layers: opened out, it is the whole piece.";
const TWICE: &str = "\u{D7}2: there are two of this seam, one on each half of the garment, because \
                     the piece cut on the fold is whole.";
const SINGLE: &str = "\"Cut 1\" without \"on the fold\": cut it from a single layer of fabric, with the \
                      right side of the fabric facing up and the printed side of the paper facing up.";
const WAVY: &str = "Wavy edge: it is longer than the edge it is sewn to, on purpose. Gather it before \
                    you pin: sew two rows of long stitches near the cut edge, then pull their threads \
                    until it is as long as the other edge,";
/// Said once, before the first step: first what is to be carried from the paper to the fabric.
const MARKS: &str = "Before you lift the paper off the fabric, snip 3 mm into the edge at each notch, \
                     and mark the dart lines, circles and crosses on the wrong side with tailor's \
                     chalk. How every seam is sewn, unless a step says otherwise. Lay the two edges \
                     one on the other, right sides together (the right side is the one that shows \
                     when you wear the garment). Use thread of the colour of the fabric and stitches \
                     2.5 mm long, and try them first on a scrap with two layers. Match the notches, the short lines across the \
                     edges, and pin. The dashed line is the seam line";
const ONE_CM: &str = ", 1 cm inside the cut edge: sew at that distance from the edge.";
/// Along the zip of the fly the allowance is wider.
const TWO_WIDTHS: &str = ". Its distance from the cut edge is not the same everywhere, from 1 cm to \
                          1.5 cm: measure it on the pattern before each seam, and sew at that \
                          distance from the edge.";
const AFTER_SEAM: &str = " Sew a few stitches backwards at each end. Take out the pins. Zigzag the two \
                          cut edges, so that they do not fray. Then press the seam allowances open: \
                          they are the strips between the seam and the cut edges. Sew together the \
                          edges";
/// Where the way to do a step begins, after what the step is: compared on its own.
const HOW: [&str; 16] = [
    ". The seams that end at this edge ",
    ". By now the two parts are closed all round: ",
    ". By now each leg is a tube: ",
    ". One leg goes inside the other, ",
    ". Where the seam is most curved, ",
    ", one at a time. Do not cut a dart open: ",
    ". Do not cut a dart open: ",
    ". By now the \u{93}",
    ". Do not press this seam open: ",
    ". Fold the edge to the wrong side along the dashed line, tuck the cut edge under, press, and sew \
     close to the inner fold.",
    ". Tack the opening closed, ",
    ". Fold 1 cm to the wrong side along one long edge and press. ",
    ": fold the seam allowance to the wrong side along the dashed line, press and sew it down. ",
    ". Where the edge goes all the way round, join the two short ends of the strip into a ring, ",
    ". Fold the two short ends of the strip 1 cm to the wrong side. ",
    ". Join the two short ends of the strip into a ring, ",
];

const GARMENTS: [Garment; 21] = [
    Garment {
        name: "gonna-elastico",
        pieces: &[
            "Piece 1: cut 1 on the fold",
            "Piece 2: cut 1 pair (2 mirrored)",
            "Casing: cut 1 ",
        ],
        fabric: "1.6 m",
        steps: "1. Sew A to A. 2. Join the two halves: sew B to B. 3. Close the casing into a ring: ",
        seams: &["Casing to Piece 1 and Piece 2: 1055.6 mm"],
    },
    Garment {
        name: "pantaloni-elastico",
        pieces: &["[Davanti]: cut 1 pair (2 mirrored)", "Casing: cut 1 "],
        fabric: "2.3 m",
        steps: "1. Sew dart E. 2. Sew B to B. 3. Sew C to C. 4. Sew D to D. 5. Join the two halves: \
                sew A to A. 6. Join the two halves: sew F to F. 7. Join the two halves: sew G to G. \
                8. Close the casing into a ring: ",
        seams: &["Casing to [Davanti] and [Dietro]: 1054.4 mm"],
    },
    Garment {
        name: "gonna-volant",
        pieces: &["Piece 1: cut 1 on the fold", "Flounce 3 of 3: cut 1"],
        fabric: "1.8 m",
        steps: "1. Sew A to A. 2. Join the two halves: sew B to B from the bottom up to the circle \
                marked \"opening\" (23 cm from the top of this seam). Above it the centre back \
                stays open so that you can put the garment on: the zip goes there. 3. Put the 22 cm \
                zip into seam B. 4. Sew on the strip of the waistband. 5. Make the flounce, letter C. ",
        seams: &[
            "Piece 2 with its mirrored copy: 626.5 and 626.5 mm",
            "Flounce with Piece 2 and Piece 1: 1550.4 mm",
        ],
    },
    Garment {
        name: "abito-volant",
        pieces: &[
            "[Gonna davanti]: cut 1 on the fold",
            "Flounce 2 of 2: cut 1 pair (2 mirrored)",
        ],
        fabric: "2 m",
        steps: "1. Sew darts A, B, G and H. 2. Sew C to C and D to D. 3. Sew E to E and F to F. 4. \
                Make the flounce, letter P. ",
        seams: &["[Dietro] with its mirrored copy: 336.6 and 336.6 mm"],
    },
    Garment {
        name: "gonna",
        pieces: &[
            "[Davanti]: cut 1 pair (2 mirrored)",
            "[Dietro]: cut 1 pair (2 mirrored)",
        ],
        fabric: "1.5 m",
        steps: "1. Sew dart B. 2. Sew A to A. 3. Sew the hem.",
        seams: &[
            "[Dietro] with [Davanti]: 619.9 and 619.9 mm",
            "[Dietro], dart: 180.0 and 180.0 mm",
        ],
    },
    Garment {
        name: "gonna-piega",
        pieces: &[
            "[Davanti]: cut 1 on the fold",
            "[Dietro]: cut 1 pair (2 mirrored)",
        ],
        fabric: "1.5 m",
        steps: "1. Sew dart B. 2. Sew A to A. 3. Join the two halves: sew C to C from the bottom up \
                to the circle marked \"opening\" (23 cm from the top of this seam). Above it the \
                centre back stays open so that you can put the garment on: the zip goes there. 4. Put the 22 cm zip into seam C. 5. Sew on the strip of the waistband. 6. Sew the hem.",
        seams: &[
            "[Dietro] with [Davanti] \u{D7}2: 619.9 and 619.9 mm",
            "[Dietro] with its mirrored copy: 626.5 and 626.5 mm",
        ],
    },
    Garment {
        name: "gonna-guidata",
        pieces: &[
            "Piece 1: cut 1 on the fold",
            "Piece 2: cut 1 pair (2 mirrored)",
        ],
        fabric: "1.5 m",
        steps: "1. Sew A to A. 2. Join the two halves: sew B to B from the bottom up to the circle \
                marked \"opening\" (23 cm from the top of this seam). Above it the centre back \
                stays open so that you can put the garment on: the zip goes there. 3. Put the 22 cm zip into seam B. 4. Sew on the strip of the waistband. 5. Sew the hem.",
        seams: &["Piece 2 with its mirrored copy: 626.5 and 626.5 mm"],
    },
    Garment {
        name: "gonna-ruota",
        pieces: &[
            "[Davanti]: cut 1 on the fold",
            "[Dietro]: cut 1 pair (2 mirrored)",
        ],
        fabric: "1.4 m",
        steps: "1. Sew A to A. 2. Join the two halves: sew B to B from the bottom up to the circle \
                marked \"opening\" (21 cm from the top of this seam). Above it the centre back \
                stays open so that you can put the garment on: the zip goes there. 3. Put the 20 cm zip into seam B. 4. Sew on the strip of the waistband. 5. Sew the hem.",
        seams: &[],
    },
    Garment {
        name: "corpetto",
        pieces: &[
            "[Davanti]: cut 1 pair (2 mirrored)",
            "[Dietro]: cut 1 pair (2 mirrored)",
        ],
        fabric: "0.6 m",
        steps: "1. Sew darts A, B, G and H. 2. Sew C to C and D to D. 3. Sew E to E and F to F. 4. \
                Sew the hem.",
        seams: &["[Davanti], dart: 131.2 and 131.2 mm"],
    },
    Garment {
        name: "corpetto-piega",
        pieces: &[
            "[Davanti]: cut 1 on the fold",
            "[Dietro]: cut 1 pair (2 mirrored)",
            "[Dietro]: do not sew the centre back. It stays open so that you can put the garment on. To close it you need 12 hooks and eyes.",
        ],
        fabric: "0.7 m",
        steps: "1. Sew darts A, B, G and H. 2. Sew C to C and D to D. 3. Sew E to E and F to F. 4. Finish the two open edges of the centre back. 5. Finish the neckline and the armholes with the bias strips. 6. Sew the hem.",
        seams: &["[Dietro] with [Davanti] \u{D7}2: 120.6 and 120.6 mm"],
    },
    Garment {
        name: "corpetto-manica",
        pieces: &[
            "[Davanti]: cut 1 on the fold",
            "[Dietro]: cut 1 pair (2 mirrored)",
            "[Manica]: cut 1 pair (2 mirrored)",
            "[Dietro]: do not sew the centre back. It stays open so that you can put the garment on. To close it you need 12 hooks and eyes.",
            "[Manica], free edge drawn as a wavy line: gather from 516.0 to 322.5 mm. An elastic \
             in the hem gathers it: you need about 70 cm of elastic 5 mm wide.",
        ],
        fabric: "0.8 m",
        steps: "1. Sew darts A, B, G and H. 2. Sew C to C and D to D. 3. Sew E to E and F to F. 4. \
                Sew K to K. 5. Sew I to I, gathering the longer side. 6. Sew J to J, gathering the \
                longer side. 7. Finish the two open edges of the centre back. 8. Finish the neckline with the bias strip. 9. Sew the hem.",
        seams: &[
            "[Manica] with [Davanti] \u{D7}2: gather from 268.1 to 191.5 mm",
            "[Manica] with [Manica]: 89.2 and 89.2 mm",
        ],
    },
    Garment {
        name: "corpetto-manica-lunga",
        pieces: &[
            "[Manica sopra]: cut 1 pair (2 mirrored)",
            "[Manica sotto]: cut 1 pair (2 mirrored)",
            "[Dietro]: do not sew the centre back. It stays open so that you can put the garment on. To close it you need 12 hooks and eyes.",
        ],
        fabric: "1.1 m",
        steps: "1. Sew darts A, B, G and H. 2. Sew C to C and D to D. 3. Sew E to E and F to F. 4. Sew L to L. 5. Sew M to M. 6. Sew I to I. 7. Sew J to J. 8. Sew K to K. 9. Finish the two open edges of the centre back. 10. Finish the neckline with the bias strip. 11. Sew the hem.",
        seams: &["[Manica sotto] with [Manica sopra]: 431.1 and 431.1 mm"],
    },
    Garment {
        name: "abito",
        pieces: &[
            "[Gonna davanti]: cut 1 on the fold",
            "[Gonna dietro]: cut 1 pair (2 mirrored)",
        ],
        fabric: "1.8 m",
        steps: "1. Sew darts A, B, G and H. 2. Sew C to C and D to D. 3. Sew E to E and F to F. 4. \
                Sew N to N. 5. Sew J to J and K to K. 6. Sew L to L and M to M. 7. The centre back \
                stays open from the finished top edge of the garment down to the circle marked \"opening\" (55 cm in all), so that you \
                can put the garment on: the zip goes there. Do not sew I. 8. Join the two halves: \
                sew O to O from the bottom up to the circle marked \"opening\" (21 cm from the top of this seam, not from the top of the garment). Leave it open above the circle: that is the rest of the same \
                opening. 9. Put the 54 cm zip into seams I and O. 10. Finish the neckline and the armholes with the bias strips. 11. Sew the hem.",
        seams: &["[Dietro] with its mirrored copy: 336.6 and 336.6 mm"],
    },
    Garment {
        name: "abito-lungo",
        pieces: &["[Gonna davanti]: cut 1 pair (2 mirrored)"],
        fabric: "4.9 m",
        steps: "1. Sew darts A, B, G and H. 2. Sew C to C and D to D. 3. Sew E to E and F to F. 4. \
                Sew O to O. 5. Sew T to T. 6. Sew U to U. 7. Sew Q to Q. 8. Sew R to R. 9. Sew S to S. 10. \
                Join the two halves: sew L to L. 11. Sew J to J and K to K. 12. Sew M to M and N to N. 13. The centre back \
                stays open from the finished top edge of the garment down to the circle marked \"opening\" (55 cm in all), so that you \
                can put the garment on: the zip goes there. Do not sew I. 14. Join the two halves: sew P to P from the bottom up to the circle \
                marked \"opening\" (21 cm from the top of this seam, not from the top of the garment). Leave it open above the \
                circle: that is the rest of the same opening. 15. Put the 54 cm zip into seams I and P. 16. Finish the neckline with the bias strip. 17. Sew the hem.",
        seams: &["[Gonna davanti] with its mirrored copy: 839.8 and 839.8 mm"],
    },
    Garment {
        name: "abito-monospalla",
        pieces: &[
            "[Davanti]: cut 1",
            "[Dietro]: cut 1",
            "[Gonna davanti]: cut 1",
            "[Gonna dietro]: cut 1",
        ],
        fabric: "1.6 m",
        steps: "1. Sew darts A, B, C, D, J and K. 2. Sew E to E. 3. Sew F to F and G to G. 4. Sew H \
                to H and I to I. 5. Sew R to R. 6. Sew S to S. 7. Sew L to L and M to M. 8. Sew N to N. 9. Sew O to O, P to P and Q to Q. 10. Finish the top edge and the armhole with the bias strips. 11. Sew the hem.",
        seams: &["[Dietro] with [Davanti]: 91.1 and 91.1 mm"],
    },
    Garment {
        name: "abito-chemisier",
        pieces: &["[Gonna dietro]: cut 1 pair (2 mirrored)"],
        fabric: "2.4 m",
        steps: "1. Sew darts A, B, G and H. 2. Sew C to C and D to D. 3. Sew E to E and F to F. 4. \
                Sew N to N. 5. Sew J to J and K to K. 6. Sew L to L and M to M. 7. Join the two \
                halves: sew I to I. 8. Join the two halves: sew O to O. 9. ",
        seams: &["[Dietro] with its mirrored copy: 336.6 and 336.6 mm"],
    },
    Garment {
        name: "camicetta",
        pieces: &["[Dietro]: cut 1 on the fold"],
        fabric: "0.8 m",
        steps: "1. Sew darts A, B, G and H. 2. Sew C to C and D to D. 3. Sew E to E and F to F. 4. \
                Sew K to K. 5. Sew I to I, gathering the longer side. 6. Sew J to J, gathering the \
                longer side. 7. ",
        seams: &["[Manica] with [Dietro] \u{D7}2: gather from 326.0 to 232.9 mm"],
    },
    Garment {
        name: "camicia",
        pieces: &[
            "[Dietro]: cut 1 on the fold",
            "[Manica sopra]: cut 1 pair (2 mirrored)",
            "Collar stand: cut 2 on the fold + 1 in fusible interfacing",
            "Cuff: cut 2 + 2 in fusible interfacing",
        ],
        fabric: "1.9 m",
        steps: "1. Sew darts A and F. 2. Sew B to B and C to C. 3. Sew D to D and E to E. 4. Sew J to J. 5. Sew K to K. 6. Sew G to G. 7. Sew H to H. 8. Sew I to I. 9. Prepare the facing",
        seams: &[
            "[Manica sopra] with [Dietro] \u{D7}2: 138.1 and 138.1 mm",
            "Cuff to [Manica sopra] and [Manica sotto]: 232.4 mm",
        ],
    },
    Garment {
        name: "pantaloni",
        pieces: &[
            "[Davanti]: cut 1 pair (2 mirrored)",
            "[Dietro]: cut 1 pair (2 mirrored)",
        ],
        fabric: "2.2 m",
        steps: "1. Sew dart E. 2. Sew B to B. 3. Sew C to C. 4. Sew D to D. 5. Join the two halves: \
                sew A to A. 6. Join the two halves: sew F to F. 7. Join the two halves: sew G to G \
                from the bottom up to the circle marked \"opening\" (23 cm from the top of this \
                seam). Above it the centre back stays open so that you can put the garment on: the \
                zip goes there. 8. Put the 23 cm zip into seam G. 9. Sew on the strip of the waistband. 10. Sew the hem.",
        seams: &["[Davanti] with its mirrored copy: 356.0 and 356.0 mm"],
    },
    Garment {
        name: "pantaloni-patta",
        pieces: &["[Davanti]: cut 1 pair (2 mirrored)"],
        fabric: "2.4 m",
        steps: "1. Sew dart E. 2. Sew B to B. 3. Sew C to C. 4. Sew D to D. 5. ",
        seams: &[],
    },
    Garment {
        name: "tuta",
        pieces: &[
            "[Davanti]: cut 1 on the fold",
            "[Pantalone davanti]: cut 1 pair (2 mirrored)",
        ],
        fabric: "2.6 m",
        steps: "1. Sew darts A, B, G, H and R. 2. Sew C to C and D to D. 3. Sew E to E and F to F. \
                4. Sew O to O. 5. Sew P to P. 6. Sew Q to Q. 7. Join the two halves: sew L to L. \
                8. Sew J to J and K to K. 9. Sew M to M and N to N. 10. The centre back stays open from the finished top edge of the garment down to the circle marked \"opening\" (57 cm in all), so that you can put the garment on: the zip goes there. Do not \
                sew I. 11. Join the two halves: sew S to S. \
                12. Join the two halves: sew T to T from the bottom up to the circle marked \
                \"opening\" (23 cm from the top of this seam, not from the top of the garment). Leave it open above the circle: that \
                is the rest of the same opening. 13. Put the 56 cm zip into seams I and T. 14. Finish the neckline and the armholes with the bias strips. 15. Sew the hem.",
        seams: &[],
    },
];

/// Words of the Italian cover that no other sentence of the print has.
const ITALIAN: [&str; 17] = [
    "Stampa al 100%",
    "Come unire",
    "Ritaglia",
    "Schema di",
    "Barrati",
    "Pezzi",
    "Pezzo sulla piega",
    "bordo libero ondulato",
    "Cuciture",
    "Cuci i bordi",
    "Chiudi la pince",
    "Chiudi le pince",
    "Bordo ondulato",
    "copia in specchio",
    "Fai l'orlo",
    "la cucitura c'",
    "L'ordine in cui",
];

fn engine_of(name: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(path).expect("a golden garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{name}");
    engine
}

/// The PDF at the size of the engine, or of `sizes` nested.
fn print(engine: &mut Engine, lang: Lang, paper: Paper, sizes: &[u32]) -> Vec<u8> {
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    for _ in 0..5000 {
        engine.process();
        let ready = (engine.write_update_json()).is_some_and(|json| json.contains("exportReady"));
        if ready {
            return engine.take_export();
        }
    }
    panic!("no export");
}

/// The pages of the cover, and how many sheets come after them.
fn cover(bytes: &[u8]) -> (Vec<Page>, usize) {
    let mut pages = pdf_read::read(bytes).pages;
    let is_sheet = |p: &Page| {
        let label = |t: &String| t.contains("\u{B7} sheet ") || t.contains("\u{B7} foglio ");
        p.texts.iter().any(label)
    };
    let first = pages.iter().position(is_sheet).expect("a sheet");
    let sheets = pages.split_off(first).len();
    (pages, sheets)
}

/// The text of the cover in the order it is written, its lines joined again.
fn text(pages: &[Page]) -> String {
    let all: Vec<&str> = pages
        .iter()
        .flat_map(|p| p.texts.iter().map(String::as_str))
        .collect();
    all.join(" ")
}

/// `said` with the names in `[…]` as the English PDF writes them.
fn named(said: &str) -> String {
    let mut out = String::new();
    for (i, part) in said.split(['[', ']']).enumerate() {
        out.push_str(if i % 2 == 1 {
            shown_name(part, mou_io::lang::Lang::En).unwrap_or(part)
        } else {
            part
        });
    }
    out
}

/// The steps of `order` as what they are, without the way to do them.
fn without_how(order: &str) -> String {
    let mut out = String::new();
    let mut rest = order;
    for n in 1.. {
        // Each step ends where the next number begins.
        let end = rest.find(&format!(" {}. ", n + 1));
        let step = &rest[..end.unwrap_or(rest.len())];
        let how = HOW.iter().filter_map(|how| step.find(how)).min();
        out.push_str(&step[..how.unwrap_or(step.len())]);
        if how.is_some() {
            out.push('.');
        }
        let Some(end) = end else { return out };
        out.push(' ');
        rest = &rest[end + 1..];
    }
    out
}

/// How many steps the order of sewing has, numbered one after the other.
fn steps(cover: &str, head: &str) -> usize {
    let (_, mut rest) = cover.split_once(head).expect("an order of sewing");
    let mut n = 0;
    while let Some((_, after)) = rest.split_once(&format!(" {}. ", n + 1)) {
        rest = after;
        n += 1;
    }
    n
}

/// The box of a horizontal text, a little smaller than its letters.
fn box_of(w: &Written) -> [DVec2; 2] {
    let high = 0.6 * w.size_pt / pdf_read::PT;
    // The table of widths of the reader is not exact.
    [
        w.at - DVec2::new(0.0, high),
        w.at + DVec2::new(0.93 * w.len_mm(), 0.0),
    ]
}

/// No line of the cover on another, none off the page.
fn check_page(page: &Page, what: &str) {
    let boxes: Vec<_> = page.written.iter().map(|w| (box_of(w), &w.text)).collect();
    for (i, (a, said)) in boxes.iter().enumerate() {
        assert!(a[1].x <= RIGHT_MM, "{what}: too long: {said} {a:?}");
        assert!(a[1].y <= BOTTOM_MM, "{what}: too low: {said} {a:?}");
        for (b, other) in &boxes[..i] {
            let apart = a[0].cmpge(b[1]).any() || a[1].cmple(b[0]).any();
            assert!(apart, "{what}: {said:?} on {other:?}");
        }
    }
}

#[test]
fn the_cover_of_every_golden_garment_in_english() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let dirs = std::fs::read_dir(root).expect("the golden garments");
    let count = dirs.filter(|e| e.as_ref().is_ok_and(|e| e.path().is_dir()));
    assert_eq!(count.count(), GARMENTS.len(), "a garment without its cover");

    for garment in &GARMENTS {
        let name = garment.name;
        let mut engine = engine_of(name);
        let bytes = print(&mut engine, Lang::En, Paper::A4, &[]);
        let (pages, _) = cover(&bytes);
        let said = text(&pages);
        let on_fold = said.contains(": cut 1 on the fold");
        let wavy = said.contains("gather from") && said.contains(", gathering the longer side.");
        let twice = said.contains(" \u{D7}2: ");
        let fabric = match name {
            "abito-lungo" => {
                " Fold only the first 1 m in half lengthwise. Open out the rest and cut there, \
                 from a single layer: [Gonna davanti] and [Gonna dietro]. Lay all the pieces with \
                 the grainline along the length of the fabric. On a single layer, cut a pair one at \
                 a time: turn the paper face down for the second one."
            }
            "abito-monospalla" => {
                " Cut it opened out, in a single layer, and lay the pieces with the grainline along \
                 the length of the fabric."
            }
            // So are the rings of a flounce round the hem.
            "gonna-volant" => {
                " Fold only the first 1.4 m in half lengthwise. Open out the rest and cut there, \
                 from a single layer: the flounce. Lay all the pieces with the grainline along the \
                 length of the fabric."
            }
            // The parts of the fly are cut once.
            "pantaloni-patta" => {
                " Fold only the first 2.1 m in half lengthwise. Open out the rest and cut there, \
                 from a single layer: Fly facing and Fly guard. Lay all the pieces with the \
                 grainline along the length of the fabric."
            }
            _ => FOLDED,
        };
        let mut expected = vec![
            "Print at 100% (actual size), not fitted to the page. Measure this square: each side \
             must be 10 cm long."
                .to_owned(),
            "Sheet plan".to_owned(),
            "How to join the sheets Cut every sheet along its frame. Lay each sheet over the edge \
             of the one before it, so that the small crosses and the lines of the pattern match, \
             then tape them together. Follow the numbers on the sheet plan: row by row, from left \
             to right. Pattern pieces"
                .to_owned(),
            format!(
                "Fabric You need {} of fabric 140 cm wide. This includes an allowance for \
                 shrinkage.{}",
                garment.fabric,
                named(fabric)
            ),
        ];
        expected.extend(garment.pieces.iter().chain(garment.seams).map(|s| named(s)));
        let widths = if name == "pantaloni-patta" {
            TWO_WIDTHS
        } else {
            ONE_CM
        };
        let every_seam = format!("{MARKS}{widths}{AFTER_SEAM}");
        assert!(said.contains(&every_seam), "{name}: {said}");
        let head = "with the same letter, notch to notch, in this order: ";
        let (_, order) = said.split_once(head).expect("an order of sewing");
        let order = without_how(order);
        assert!(
            order.starts_with(garment.steps),
            "{name}: {:?} in {order}",
            garment.steps
        );
        for said_once in &expected {
            assert!(said.contains(said_once), "{name}: {said_once:?} in {said}");
        }
        let single = name == "abito-monospalla" || name == "gonna-volant";
        for (note, needed) in [
            (FOLD_NOTE, on_fold),
            (SINGLE, single),
            (TWICE, twice),
            (WAVY, wavy),
        ] {
            assert_eq!(said.contains(note), needed, "{name}: {note}");
        }
        for word in ITALIAN {
            assert!(!said.contains(word), "{name}: {word} in {said}");
        }
    }
}

/// The text of a cover has another length in the other language: nothing is cut or written over,
/// and what is counted is the same.
#[test]
fn both_languages_have_the_same_steps_and_the_same_sheets() {
    for garment in &GARMENTS {
        let mut engine = engine_of(garment.name);
        for (paper, sizes) in [
            (Paper::A4, &[][..]),
            (Paper::A0, &[]),
            (Paper::A0, &[38, 44, 54]),
        ] {
            let counted = [(Lang::En, "in this order:"), (Lang::It, "in quest'ordine:")].map(
                |(lang, head)| {
                    let what = format!("{} {paper:?} {sizes:?} {lang:?}", garment.name);
                    let bytes = print(&mut engine, lang, paper, sizes);
                    if let Some(dir) = std::env::var_os("MOU_COVER_OUT") {
                        let nested = if sizes.is_empty() { "" } else { "-nested" };
                        let name = format!("{}-{lang:?}-{paper:?}{nested}.pdf", garment.name);
                        let path = std::path::Path::new(&dir).join(name);
                        std::fs::write(path, &bytes).expect("a file");
                    }
                    let (pages, sheets) = cover(&bytes);
                    for page in &pages {
                        check_page(page, &what);
                    }
                    (steps(&text(&pages), head), sheets)
                },
            );
            assert!(counted[0].0 > 0, "{}", garment.name);
            assert_eq!(counted[0], counted[1], "{} {paper:?}", garment.name);
        }
    }
}

/// The Italian of what a beginner cannot guess: how a seam is sewn, a piece cut once, an opening
/// measured from the top of its seam, and what to do before cutting a garment that cannot be put on.
#[test]
fn the_italian_cover_says_what_a_beginner_cannot_guess() {
    let once = "Come si fa ogni cucitura, se il passo non dice altro. Metti i due bordi uno sull'altro, \
                dritto contro dritto";
    let single =
        "in un solo strato, con il dritto del tessuto in alto e le scritte della carta in alto.";
    let of = |name: &str| {
        let bytes = print(&mut engine_of(name), Lang::It, Paper::A4, &[]);
        text(&cover(&bytes).0)
    };
    let marks = "Prima di togliere la carta dal tessuto, fai un taglietto di 3 mm nel bordo a ogni \
                 tacca, e segna sul rovescio, con il gesso da sarta, le linee delle pince, i \
                 cerchietti e le croci. Come si fa ogni cucitura";
    for garment in &GARMENTS {
        let said = of(garment.name);
        assert!(said.contains(marks), "{}: {said}", garment.name);
        assert_eq!(said.matches(once).count(), 1, "{}: {said}", garment.name);
        let tight = garment.name == "abito-monospalla";
        let cut_once = tight || garment.name == "gonna-volant";
        assert_eq!(said.contains(single), cut_once, "{}: {said}", garment.name);
        assert_eq!(
            said.contains("Correggilo nell'app prima di tagliare."),
            tight,
            "{}: {said}",
            garment.name
        );
        assert!(!said.contains("cm dall'alto"), "{}: {said}", garment.name);
    }
    let dress = of("abito");
    let from = "(a 21 cm dalla cima di questa cucitura, non dall'alto del capo)";
    assert!(dress.contains(from), "{dress}");
    let flat = of("abito-monospalla");
    let laid = "si taglia aperta, in un solo strato, con il drittofilo nel senso della lunghezza.";
    assert!(flat.contains(laid), "{flat}");
}

/// IT 44 is not EU 44: the cover says the body, alone and for each size of a nested print, and a
/// body with a measurement of its own has no size to choose.
#[test]
fn the_cover_says_the_body_it_is_for() {
    let mut engine = engine_of("gonna");
    for (lang, alone, nested) in [
        (
            Lang::En,
            "For a body with bust 92 cm, waist 72 cm, hips 98 cm. Choose your size by these \
             measurements, not by the number.",
            [
                "Size IT 54",
                "bust 1",
                "Size IT 44",
                "bust 92 cm, waist 72 cm, hips 98 cm",
            ],
        ),
        (
            Lang::It,
            "Per un corpo con seno 92 cm, vita 72 cm, fianchi 98 cm. Scegli la taglia da queste \
             misure, non dal numero.",
            [
                "Taglia 54",
                "seno 1",
                "Taglia 44",
                "seno 92 cm, vita 72 cm, fianchi 98 cm",
            ],
        ),
    ] {
        let (pages, _) = cover(&print(&mut engine, lang, Paper::A4, &[]));
        let said = text(&pages);
        assert!(said.contains(alone), "{said}");
        let (pages, _) = cover(&print(&mut engine, lang, Paper::A4, &[44, 54]));
        let said = text(&pages);
        let mut rest = said.as_str();
        for of in nested {
            let (_, after) = rest
                .split_once(of)
                .unwrap_or_else(|| panic!("{of}: {said}"));
            rest = after;
        }
        assert!(!said.contains(alone), "{said}");
    }
    engine.submit(Command::Edit {
        edit: mou_core::Edit::SetMeasurement {
            key: mou_core::Measurement::Waist,
            value_mm: 745.0,
        },
        gesture: None,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let (pages, _) = cover(&print(&mut engine, Lang::En, Paper::A4, &[]));
    let said = text(&pages);
    assert!(said.contains("For a body with bust "), "{said}");
    assert!(said.contains("waist 74.5 cm"), "{said}");
    assert!(!said.contains("Choose your size"), "{said}");
}

/// 4 mm of allowance: a snip of 3 would reach the seam. The marks and the distance follow what is
/// drawn.
#[test]
fn a_narrow_allowance_is_not_snipped() {
    let mut engine = engine_of("gonna");
    let pattern = &engine.scene().pattern;
    let side = pattern.seams().seams[0].sides[0];
    let piece = pattern
        .seam_pieces()
        .nth(side.piece as usize)
        .expect("a piece");
    let curve = pattern.view().pieces[side.piece as usize].edges[side.edge as usize].curve;
    engine.submit(Command::Edit {
        edit: mou_core::Edit::SetEdgeAllowance {
            edge: mou_core::EdgeKey { piece, curve },
            mm: Some(4.0),
        },
        gesture: None,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    for (lang, snip, chalk, widths) in [
        (
            Lang::En,
            "snip 3 mm",
            "mark each notch with tailor's chalk: do not cut into the edge, the seam is too close.",
            "from 0.4 cm to 1 cm: measure it",
        ),
        (
            Lang::It,
            "un taglietto di 3 mm",
            "segna ogni tacca con il gesso da sarta: non tagliare il bordo, la cucitura \u{E8} troppo \
             vicina.",
            "va da 0,4 cm a 1 cm: misurala",
        ),
    ] {
        let said = text(&cover(&print(&mut engine, lang, Paper::A4, &[])).0);
        assert!(!said.contains(snip), "{said}");
        for what in [chalk, widths] {
            assert!(said.contains(what), "{what}: {said}");
        }
    }
}
