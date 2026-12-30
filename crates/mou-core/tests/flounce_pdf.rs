//! The cascading flounce on paper (M8-T5), in both languages: what the sheets and the cover of a real
//! garment say, and in what order it is sewn.

#[path = "common/fly.rs"]
#[allow(dead_code)]
mod common;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use common::{SIZES, edit, load, settle};
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine, FlounceSpec, GestureId,
    Lang, Paper,
};

const HEM: CurveId = CurveId(1);
const SIDE: CurveId = CurveId(14);
/// Round the body, between the bodice and the skirt.
const WAIST: CurveId = CurveId(4);

fn with(name: &str, size: u32, curve: CurveId) -> Engine {
    let mut engine = load(name, size);
    let gesture = GestureId(700);
    let flounce = Some(FlounceSpec {
        depth_mm: 80.0,
        fullness: 2.0,
    });
    engine.submit(Command::SetFlounce {
        curve,
        flounce,
        gesture,
    });
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    engine
}

fn pdf(engine: &mut Engine, lang: Lang, paper: Paper, sizes: &[u32]) -> Vec<u8> {
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    assert!(pdf.starts_with(b"%PDF-"));
    pdf
}

/// Every word of the print, in its order.
fn print(engine: &mut Engine, lang: Lang, sizes: &[u32]) -> String {
    let pdf = pdf_read::read(&pdf(engine, lang, Paper::A0, sizes));
    let texts = pdf.pages.into_iter().flat_map(|p| p.texts);
    texts.collect::<Vec<_>>().join(" ")
}

/// All of `said` is there, one after the other.
#[track_caller]
fn in_order(text: &str, said: &[&str]) {
    let mut from = 0;
    for s in said {
        let at = text[from..].find(s);
        let at = at.unwrap_or_else(|| panic!("not there, or too early: {s}\n{text}"));
        from += at + s.len();
    }
}

#[test]
fn on_a_hem_it_is_in_the_place_of_the_hem() {
    let mut engine = with("gonna-ruota", 44, HEM);
    let en = print(&mut engine, Lang::En, &[]);
    in_order(
        &en,
        &[
            "Flounce 1 of 6: cut 1",
            "cut it from a single layer of fabric",
            "Open out the rest and cut there, from a single layer: the flounce.",
            "numbered 1 to 6: cut 1 of each. The inner curve",
            "the garment has no hem: the allowance there is 1 cm",
            "Make the flounce, letter C.",
            "Last of all sew the end of the last piece to the start of Flounce 1",
            "Before you attach the flounce, make a narrow rolled hem on the outer curve",
            "Then clip the allowance on the thin lines",
            "Sew C to C: lay the flounce on the right side of the garment, right sides together",
            "The start of Flounce 1 goes at the centre back.",
            "Do not press this seam open: zigzag the two seam allowances together.",
            "press the allowances towards the garment",
            "This edge gets no other hem.",
            "flounce here, no hem",
            "rolled hem",
        ],
    );
    assert!(!en.contains("Volant") && !en.contains("volant"));
    let it = print(&mut engine, Lang::It, &[]);
    in_order(
        &it,
        &[
            "Volant 1 di 6: ",
            "il capo non ha orlo",
            "Prepara il volant, lettera C.",
            "Prima di attaccare il volant fai un orlino arrotolato",
            "Poi intaglia il margine sulle linee sottili",
            "Cuci C con C: appoggia il volant sul dritto del capo, dritto contro dritto",
            "L'inizio di Volant 1 va al centro dietro.",
            "Questo bordo non ha altro orlo.",
            "qui il volant, niente orlo",
        ],
    );
    assert!(!it.contains("lounce") && !it.contains("Fai l'orlo"));
}

#[test]
fn in_a_seam_it_goes_in_before_the_seam_is_sewn() {
    let mut engine = with("abito", 44, SIDE);
    let en = print(&mut engine, Lang::En, &[]);
    in_order(
        &en,
        &[
            "There are two flounces, one for each side of the body",
            "Make two flounces: one from the pieces cut like the paper",
            "first the straight end marked \"rolled hem\", then the outer curve, all the way to",
            "Do not stop at the point: carry the hem on across the allowance",
            "before you sew seam N. Do this on both sides of the body",
            "The end marked \"top\" goes up.",
            "Put the tip of the pointed end where the dashed lines of the piece cross",
            "The straight end stops on the dashed line that crosses this seam",
            "8. ",
            "The flounce stays in between: sew all three layers at once, Skirt front, the flounce and Skirt back.",
            "turn them towards Skirt front. The flounce falls over Skirt back.",
            "flounce here, on the right side",
        ],
    );
    // On the sheets, in the order the pieces have there.
    for said in ["top, pointed end", "bottom"] {
        assert!(en.contains(said), "{said}: {en}");
    }
    // Each step starts a line.
    let read = pdf_read::read(&pdf(&mut engine, Lang::En, Paper::A0, &[]));
    let starts = |said: &str| {
        read.pages
            .iter()
            .flat_map(|p| &p.texts)
            .any(|t| t.starts_with(said))
    };
    assert!(starts("7. Tack the flounce") && starts("5. Before you attach"));
    let it = print(&mut engine, Lang::It, &[]);
    in_order(
        &it,
        &[
            "I volant sono due, uno per lato del corpo",
            "Imbastisci il volant su Gonna davanti prima di cucire la cucitura N.",
            "Cuci N con N. Il volant resta in mezzo: cuci insieme tutti e tre gli strati, Gonna davanti, il volant e Gonna dietro.",
            "girali verso Gonna davanti. Il volant cade sopra Gonna dietro.",
            "Fai l'orlo.",
        ],
    );
}

/// Round the waist it hangs from the bodice: it is tacked there, once its side seams are closed, and
/// the allowances go up.
#[test]
fn round_the_waist_it_hangs_from_the_bodice() {
    let mut engine = with("abito-monospalla", 44, WAIST);
    in_order(
        &print(&mut engine, Lang::En, &[]),
        &[
            "Sew H to H and I to I.",
            "Sew R to R.",
            "the flounce is now a closed ring",
            "Tack the flounce to Front and Back before you sew seams L, M, N, O, P and Q.",
            "The start of Flounce 1 goes at",
            "Front, the flounce and Skirt front.",
            "turn them towards Front. The flounce falls over Skirt front.",
            "turn them towards Back. The flounce falls over Skirt back.",
        ],
    );
    in_order(
        &print(&mut engine, Lang::It, &[]),
        &[
            "Imbastisci il volant su Davanti e Dietro prima di cucire le cuciture L, M, N, O, P e Q.",
            "L'inizio di Volant 1 va al",
            "girali verso Davanti. Il volant cade sopra Gonna davanti.",
        ],
    );
}

/// The zip of the one-shoulder dress: down the side of the bodice and 20 cm into the skirt.
fn zip_down_the_side(engine: &mut Engine) {
    for (curve, mm) in [(CurveId(2), None), (SIDE, Some(200.0))] {
        let (from, kind) = (ClosureFrom::Start, ClosureKind::Zip);
        let closure = Some(Closure { from, mm, kind });
        edit(engine, Edit::SetClosure { curve, closure });
    }
}

/// With a zip down the side and past the waist it is no ring: two ends, hemmed, at the zip.
#[test]
fn round_a_waist_that_opens_it_ends_at_the_zip() {
    let mut engine = with("abito-monospalla", 44, WAIST);
    zip_down_the_side(&mut engine);
    let en = print(&mut engine, Lang::En, &[]);
    in_order(
        &en,
        &[
            "Make the flounce, letter T.",
            "first the two ends marked \"rolled hem\", then the outer curve",
            "Tack the flounce to Front and Back before you sew seams L, M, N, O, P and Q.",
            "Its two finished ends go at the two edges of the opening, on the dashed lines.",
            "opening",
        ],
    );
    assert!(!en.contains("closed ring") && !en.contains("The start of Flounce 1"));
    let it = print(&mut engine, Lang::It, &[]);
    let said = "Le sue due estremit\u{E0} finite vanno ai due bordi dell'apertura";
    assert!(it.contains(said) && !it.contains("anello chiuso"));
}

#[test]
fn a_nested_print_says_each_size() {
    let mut engine = with("gonna-ruota", 44, HEM);
    engine.submit(Command::CheckSizes {});
    settle(&mut engine);
    let en = print(&mut engine, Lang::En, &[38, 44, 54]);
    for said in ["38 centre back", "44 centre back", "54 centre back"] {
        assert!(en.contains(said), "{said}\n{en}");
    }
    assert!(!en.contains("Volant") && !en.contains("volant"));
}

/// On the ring of a shallow flounce too the name is off the letters and the words.
#[test]
fn the_name_of_a_ring_is_clear_of_its_letters() {
    let mut names = 0;
    for (name, depth_mm, fullness) in [
        ("gonna-volant", 50.0, 1.5),
        ("gonna-ruota", 40.0, 1.5),
        ("gonna-guidata", 60.0, 1.5),
        ("abito-monospalla", 40.0, 1.3),
    ] {
        let curve = if name == "abito-monospalla" {
            WAIST
        } else {
            HEM
        };
        for size in SIZES {
            let mut engine = load(name, size);
            let flounce = Some(FlounceSpec { depth_mm, fullness });
            let gesture = GestureId(700);
            engine.submit(Command::SetFlounce {
                curve,
                flounce,
                gesture,
            });
            engine.submit(Command::EndGesture { gesture });
            settle(&mut engine);
            for lang in [Lang::En, Lang::It] {
                let pdf = pdf_read::read(&pdf(&mut engine, lang, Paper::A0, &[]));
                for page in &pdf.pages {
                    let area = |w: &pdf_read::Written| {
                        let c = w.corners();
                        let low = c.iter().fold(c[0], |a, b| a.min(*b));
                        (low, c.iter().fold(c[0], |a, b| a.max(*b)))
                    };
                    let titled = |w: &&pdf_read::Written| {
                        let ring = w.text.starts_with("Flounce ") || w.text.starts_with("Volant ");
                        ring && w.size_pt > 9.5 && w.text.ends_with(|c: char| c.is_ascii_digit())
                    };
                    for title in page.written.iter().filter(titled) {
                        names += 1;
                        let (low, high) = area(title);
                        for other in &page.written {
                            let (from, to) = area(other);
                            let apart = from.cmpge(high).any() || to.cmple(low).any();
                            let same = std::ptr::eq(title, other);
                            let (title, other) = (&title.text, &other.text);
                            assert!(same || apart, "{name} {size}: {other:?} on {title:?}");
                        }
                    }
                }
            }
        }
    }
    assert!(names > 40, "{names}");
}

/// The prints to look at, in `out/prove/M8-volant`.
#[test]
#[ignore = "writes the PDFs"]
fn write_the_prints() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/prove/M8-volant");
    std::fs::create_dir_all(dir).expect("the folder");
    for (name, curve, tag) in [
        ("gonna-ruota", HEM, "hem"),
        ("abito", SIDE, "seam"),
        ("abito-monospalla", WAIST, "waist"),
        ("abito-monospalla", WAIST, "zip"),
        // The two reference garments, as they are.
        ("gonna-volant", HEM, "golden"),
        ("abito-volant", SIDE, "golden"),
    ] {
        let mut engine = if tag == "golden" {
            load(name, 44)
        } else {
            with(name, 44, curve)
        };
        if tag == "zip" {
            zip_down_the_side(&mut engine);
        }
        engine.submit(Command::CheckSizes {});
        settle(&mut engine);
        for (lang, l) in [(Lang::En, "en"), (Lang::It, "it")] {
            for (paper, p) in [(Paper::A4, "a4"), (Paper::A0, "a0")] {
                for (sizes, n) in [(&[][..], "44"), (&[38, 44, 54], "38-44-54")] {
                    let to = format!("{dir}/{name}-{tag}-flounce-{n}-{p}-{l}.pdf");
                    std::fs::write(to, pdf(&mut engine, lang, paper, sizes)).expect("written");
                }
            }
        }
    }
}
