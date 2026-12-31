//! The order of sewing of the app (`PatternView.sewing`) and that of the print are the same steps in
//! the same order: for every golden garment and every example, as they are, with a facing on every
//! border, with a waistband that is a piece, with a slit, with a flounce on a neckline or a waist and
//! with buttons down a centre;
//! as they are, nested too.
//!
//! The print is read back from the PDF, in English, and in Italian too for the garments with a
//! flounce and for those with a collar and cuffs. It teaches a step in several paragraphs; what a
//! paragraph starts with says which step it opens, and one that is not known here fails: a new
//! step of the print has to be in the list too.

#[path = "common/collared.rs"]
#[allow(dead_code, reason = "shared by the tests of the collars")]
mod collared;
#[path = "common/documents.rs"]
mod documents;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use collared::shirt;
use documents::documents;
use mou_core::{
    ClosurePlace, Command, CurveId, Edit, Engine, FlounceSpec, GestureId, Lang, Mode, Paper,
    SewingStepKind, SewingStepView, Slit,
};
use mou_io::lang::list;
use mou_pattern::seams::letters;

const SIZES: [u32; 3] = [38, 44, 54];

#[derive(Clone, Copy, Debug, PartialEq)]
enum With {
    Nothing,
    /// A facing on every border that takes one.
    Facings,
    /// A waistband on the first line, which is the waist of the garments that have one.
    Band,
    /// Buttons down a centre, front or back, which a waist may go over.
    Buttons(CurveId),
    /// A slit at the centre back.
    Slit,
    /// A flounce on the first line: a waist, or a neckline.
    Flounce,
}

fn open(json: &str, size: u32, with: With) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::SetLanguage { lang: Lang::En });
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let faceable = engine.scene().pattern.view().faceable.clone();
    let edits: Vec<Edit> = match with {
        With::Nothing => Vec::new(),
        With::Facings => {
            let mm = Some(60.0);
            let all = faceable.into_iter();
            all.map(|curve| Edit::SetFacing { curve, mm }).collect()
        }
        With::Band => vec![Edit::SetBand {
            curve: CurveId(0),
            mm: Some(40.0),
        }],
        With::Flounce => {
            let gesture = GestureId(2);
            engine.submit(Command::SetFlounce {
                curve: CurveId(0),
                flounce: Some(FlounceSpec::FIRST),
                gesture,
            });
            engine.submit(Command::EndGesture { gesture });
            assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
            Vec::new()
        }
        With::Buttons(curve) => {
            let gesture = GestureId(3);
            let mm = Some(18);
            engine.submit(Command::SetButtons { curve, mm, gesture });
            engine.submit(Command::EndGesture { gesture });
            assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
            // Buttons that alone would shut the wearer out go in after a zip down the other centre (D233).
            if !engine
                .document()
                .edges
                .centres()
                .any(|(_, k)| k.button_mm().is_some())
            {
                let other = if curve == CurveId::CENTRE_FRONT {
                    CurveId::CENTRE_BACK
                } else {
                    CurveId::CENTRE_FRONT
                };
                for (gesture, command) in [
                    (
                        GestureId(4),
                        Command::SetZip {
                            curve: other,
                            on: true,
                            gesture: GestureId(4),
                        },
                    ),
                    (
                        GestureId(5),
                        Command::SetButtons {
                            curve,
                            mm,
                            gesture: GestureId(5),
                        },
                    ),
                ] {
                    engine.submit(command);
                    engine.submit(Command::EndGesture { gesture });
                    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
                }
            }
            // With a waistband too, where there is none.
            vec![Edit::SetBand {
                curve: CurveId(0),
                mm: Some(40.0),
            }]
        }
        With::Slit => vec![Edit::SetSlit {
            curve: CurveId::CENTRE_BACK,
            slit: Some(Slit {
                from: mou_core::ClosureFrom::End,
                mm: 200.0,
            }),
        }],
    };
    for edit in edits {
        engine.submit(Command::Edit {
            edit,
            gesture: None,
        });
        assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    }
    engine
}

/// The paragraphs of the order of sewing of the PDF, or why there is no PDF.
fn printed(engine: &mut Engine, sizes: &[u32], lang: Lang) -> Result<Vec<String>, String> {
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    for _ in 0..5000 {
        engine.process();
        let Some(json) = engine.write_update_json().map(str::to_owned) else {
            continue;
        };
        if json.contains("commandRejected") {
            return Err(json);
        }
        if json.contains("exportReady") {
            let pages = pdf_read::read(&engine.take_export()).pages;
            let texts: Vec<_> = pages.iter().flat_map(|p| p.texts.clone()).collect();
            let all = texts.join(" ");
            let head = match lang {
                Lang::En => "in this order: ",
                Lang::It => "in quest'ordine: ",
            };
            let (_, order) = all.split_once(head).expect("an order");
            return Ok(paragraphs(order));
        }
    }
    panic!("no export");
}

fn paragraphs(order: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = order;
    for n in 1.. {
        let own = rest
            .strip_prefix(&format!("{n}. "))
            .unwrap_or_else(|| panic!("no step {n}: {rest}"));
        let Some(end) = own.find(&format!(" {}. ", n + 1)) else {
            out.push(own.to_owned());
            break;
        };
        out.push(own[..end].to_owned());
        rest = &own[end + 1..];
    }
    out
}

/// The letters `said` sews, "C to C and D to D", or leaves open, "Do not sew C and D".
fn letters_in(said: &str) -> String {
    let words: Vec<&str> = said
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    // "IT" is of a size.
    let capitals = |w: &str| w.chars().all(|c| c.is_ascii_uppercase());
    let letter = |w: &str| w.len() <= 2 && w != "IT" && capitals(w);
    let mut out: Vec<&str> = (words.windows(3))
        .filter(|w| letter(w[0]) && ["to", "con"].contains(&w[1]) && w[0] == w[2])
        .map(|w| w[0])
        .collect();
    if out.is_empty() {
        out.extend(words.into_iter().filter(|w| letter(w)));
    }
    out.dedup();
    out.join(" ")
}

/// The step a paragraph of the print opens; `None` if it goes on with the one before.
#[allow(clippy::too_many_lines)] // a line for every sentence
fn opens(said: &str) -> Option<String> {
    let starts = |heads: &[&str]| heads.iter().any(|h| said.starts_with(h));
    if starts(&[
        // Of a pocket, a fly, a facing and a row of buttons.
        "Open each bag outwards",
        "Close the pocket:",
        "Turn the bag towards",
        "Prepare the fly guard",
        "Open the fly facing out",
        "On the left front, fold",
        "Lay the right front over",
        "On the right front, on the right side",
        "Join the pieces of each facing",
        "Join the pieces of the facing",
        "Sew a zigzag along the edge",
        "At the bottom of the button edge",
        "Trim the seam allowances",
        "Understitch",
        "Turn the facing",
        "Open the zip. By hand",
        "Sew the buttons",
        // Of a flounce, up to the seam that catches it or its own.
        "On the inner curve sew",
        "Tack the flounce to",
        "Turn the flounce away",
        // Of a waistband.
        "Join the two short ends",
        "Fold the waistband",
        "On the inside",
        "Close the garment",
        // Of a shirt collar.
        "Make the collar",
        "Sew the collar between",
        "Sew the stand with",
        "Gather the neckline until it fits the stand",
        "Sew the hook and eye inside",
        // Of a cuff.
        "At the end of the sleeve, press",
        "Close the cuff",
        "Gather the end of the sleeve",
        "Fold the cuff",
        // Of an elastic in its casing.
        "Fold the casing",
        "Cut the elastic",
        "Sew down the bit of the casing",
    ]) || said.starts_with("Cut ") && said.contains(" of the elastic ")
    {
        return None;
    }
    let lettered = said.starts_with("Sew ") && letters_in(said).len() == 1;
    let of_a_part = [
        "the waistband",
        "lay the facing on the edge",
        "on the right front only",
        "fly facing",
        "lay the flounce on",
        "lay the cuff round",
        "lay the casing on",
    ];
    let edge = |s: &str| ["neckline", "armhole", "top edge", "button edge", "edge"].contains(&s);
    let faced =
        said.starts_with("Sew ") && (said.split(['(', ')']).nth(1)).is_some_and(|s| edge(s.trim()));
    if faced || lettered && of_a_part.iter().any(|w| said.contains(w)) {
        return None;
    }
    let finish = |what: &str| said.strip_prefix("Finish ").map(|s| s.starts_with(what));
    Some(if let Some(rest) = said.strip_prefix("Sew dart") {
        let end = rest.find(". Do not cut").unwrap_or(rest.len());
        format!("dart {}", letters_in(&rest[..end]))
    } else if starts(&["Prepare pocket"]) {
        "pocket".into()
    } else if starts(&["Make the flounce", "Before you attach the flounce"]) {
        "flounce".into()
    } else if starts(&["Prepare the fly facing"]) {
        "fly".into()
    } else if starts(&["Prepare the facing", "Prepare facing"]) {
        "facings".into()
    } else if starts(&[
        "Prepare the waistband",
        "Prepare the parts of the waistband",
    ]) {
        "band".into()
    } else if starts(&["Prepare the collar"]) {
        "collar".into()
    } else if starts(&["Prepare the cuff"]) {
        "cuff".into()
    } else if starts(&[
        "Close the casing",
        "Join the pieces of the casing",
        "Make the hem at the end",
    ]) {
        "elastic".into()
    } else if starts(&["Put the "]) {
        "zip".into()
    } else if starts(&["Sew on the strip of the waistband"]) {
        "waist strip".into()
    } else if finish("the two open edges") == Some(true) {
        let back = said.contains("edges of the centre back");
        format!("open {}", if back { "back" } else { "front" })
    } else if starts(&["Where it says"]) {
        "overlap seam".into()
    } else if starts(&["At the centre front the waistband goes over"]) {
        "overlap front".into()
    } else if starts(&["At the centre back the waistband goes over"]) {
        "overlap back".into()
    } else if finish("the slit") == Some(true) {
        "slit".into()
    } else if let Some((edges, _)) = said
        .strip_prefix("Finish ")
        .and_then(|s| s.split_once(" with the bias strip"))
    {
        format!("bias {edges}")
    } else if starts(&["Sew the hem"]) {
        "hem".into()
    } else if starts(&["Make the buttonhole"]) {
        "buttons".into()
    } else if starts(&["Sew ", "Join the two halves", "Do not sew ", "The centre "]) {
        format!("sew {}", letters_in(said))
    } else {
        panic!("a step the list does not know: {said}")
    })
}

/// [`opens`] for the Italian print of the garments with a flounce or a collar, the steps named as
/// there.
fn opens_it(said: &str) -> Option<String> {
    let starts = |heads: &[&str]| heads.iter().any(|h| said.starts_with(h));
    if starts(&["Unisci i pezzi della coulisse"]) {
        return Some("elastic".into());
    }
    if starts(&[
        // Of a facing and a row of buttons.
        "Fai lo zigzag lungo il bordo",
        "In fondo al bordo dei bottoni",
        "Rifila a 5 mm i margini",
        "Fai il sottopunto",
        "Rivolta la paramontura",
        "Rivolta le paramonture",
        "Unisci i pezzi ",
        "Cuci i bottoni",
        // Of a flounce.
        "Sulla curva interna cuci",
        "Imbastisci il volant su",
        "Gira il volant in fuori",
        // Of a shirt collar.
        "Fai il colletto",
        "Cuci il colletto tra",
        "Cuci il listino con",
        "Arriccia lo scollo finch\u{E9} combacia con il listino",
        "All'interno ",
        "Cuci il gancetto",
        // Of a cuff.
        "In fondo alla manica stira",
        "Chiudi il polsino",
        "Arriccia il fondo della manica",
        "Piega il polsino",
        // Of an elastic in its casing.
        "Piega la coulisse",
        "Taglia l'elastico",
        "Cuci il tratto della coulisse",
    ]) || said.starts_with("Taglia ") && said.contains(" dell'elastico ")
        || starts(&["Cuci "])
            && [
                ": appoggia il volant sul dritto",
                ": con la manica sul dritto appoggia il polsino",
                ": appoggia la coulisse sul capo",
                ": con il capo sul dritto appoggia la paramontura",
            ]
            .iter()
            .any(|w| said.contains(w))
    {
        return None;
    }
    Some(if let Some(rest) = said.strip_prefix("Chiudi le pince ") {
        let end = rest.find(", una alla volta").expect("the darts");
        format!("dart {}", letters_in(&rest[..end]))
    } else if let Some(rest) = said.strip_prefix("Chiudi la pince ") {
        let end = rest.find(". ").expect("the dart");
        format!("dart {}", letters_in(&rest[..end]))
    } else if starts(&["Prepara il volant", "Prima di attaccare il volant"]) {
        "flounce".into()
    } else if starts(&["Prepara la paramontura", "Prepara le paramonture"]) {
        "facings".into()
    } else if starts(&["Fai le asole"]) {
        "buttons".into()
    } else if starts(&["Prepara il colletto"]) {
        "collar".into()
    } else if starts(&["Prepara i polsini", "Prepara il polsino"]) {
        "cuff".into()
    } else if starts(&["Chiudi la coulisse", "Fai l'orlo in fondo"]) {
        "elastic".into()
    } else if starts(&["Metti la cerniera"]) {
        "zip".into()
    } else if starts(&["Cuci la striscia del cinturino"]) {
        "waist strip".into()
    } else if let Some((edges, _)) = said.strip_prefix("Rifinisci ").and_then(|s| {
        let many = s.split_once(" con le strisce in sbieco");
        many.or_else(|| s.split_once(" con la striscia in sbieco"))
    }) {
        let edges = edges
            .replace("lo scollo", "the neckline")
            .replace("i giri manica", "the armholes");
        format!("bias {}", edges.replace(" e ", " and "))
    } else if starts(&["Fai l'orlo"]) {
        "hem".into()
    } else if starts(&["Cuci ", "Unisci le due met\u{E0}", "Il centro "]) {
        format!("sew {}", letters_in(said))
    } else {
        panic!("a step the list does not know: {said}")
    })
}

/// A step without the sizes it is of, where it is not the same at every one: that of the first.
fn bare(said: &str) -> String {
    let is_sizes = |head: &str| {
        let words = head.split([' ', ',']).filter(|w| !w.is_empty());
        // "Taglia" is also "cut".
        let own = "For size sizes Size Sizes Taglia Taglie IT and e";
        let mut words = words.map(|w| w.parse::<u32>().is_ok() || own.split(' ').any(|o| o == w));
        words.all(|known| known)
    };
    match said.split_once(": ").filter(|(head, _)| is_sizes(head)) {
        Some((_, own)) => own[..1].to_uppercase() + &own[1..],
        None => said.to_owned(),
    }
}

/// The steps the paragraphs open. A flounce of several rings opens with making it, one of a ring alone
/// with its hem, which is the second paragraph of the others.
fn opened(said: &[String], lang: Lang) -> Vec<String> {
    let opens = match lang {
        Lang::En => opens,
        Lang::It => opens_it,
    };
    let mut out: Vec<String> = said.iter().filter_map(|s| opens(&bare(s))).collect();
    out.dedup_by(|a, b| a == b && a == "flounce");
    out
}

/// The steps of the list as [`opens`] names them: the darts that follow one another are one, and so
/// are the facings and the rows of buttons, which are sewn on in one go.
fn listed(engine: &Engine) -> Vec<String> {
    let said = |s: &SewingStepView| {
        let of: Vec<String> = (s.label..s.label + s.count)
            .map(|l| letters(l).to_string())
            .collect();
        match s.kind {
            SewingStepKind::Dart => format!("dart {}", of.join(" ")),
            SewingStepKind::Seam | SewingStepKind::Gathered | SewingStepKind::Close => {
                format!("sew {}", of.join(" "))
            }
            SewingStepKind::Zip => "zip".into(),
            SewingStepKind::Fly => "fly".into(),
            SewingStepKind::Band => "band".into(),
            SewingStepKind::Facing | SewingStepKind::Lap => "facings".into(),
            SewingStepKind::Collar => "collar".into(),
            SewingStepKind::Cuff => "cuff".into(),
            SewingStepKind::Elastic => "elastic".into(),
            SewingStepKind::Pocket => "pocket".into(),
            SewingStepKind::Slit => "slit".into(),
            SewingStepKind::Flounce => "flounce".into(),
            SewingStepKind::Hem => "hem".into(),
            SewingStepKind::Buttons => "buttons".into(),
            SewingStepKind::OpenEdges => match s.place {
                Some(ClosurePlace::CentreBack) => "open back".into(),
                Some(ClosurePlace::CentreFront) => "open front".into(),
                other => panic!("open at {other:?}"),
            },
            SewingStepKind::Overlap => match s.place {
                Some(ClosurePlace::CentreBack) => "overlap back".into(),
                Some(ClosurePlace::CentreFront) => "overlap front".into(),
                None => "overlap seam".into(),
                other => panic!("one over the other at {other:?}"),
            },
            SewingStepKind::WaistStrip => "waist strip".into(),
            SewingStepKind::Bias => {
                let on = s.bias.expect("the borders");
                let arms = ["the armhole", "the armholes"][usize::from(on.armholes > 1)];
                let all = [
                    (on.neckline, "the neckline"),
                    (on.top, "the top edge"),
                    (on.armholes > 0, arms),
                ];
                let all: Vec<&str> = all.iter().filter(|(on, _)| *on).map(|(_, s)| *s).collect();
                format!("bias {}", list(&all, mou_io::lang::Lang::En))
            }
        }
    };
    let mut out: Vec<String> = Vec::new();
    for step in engine.scene().pattern.view().sewing.iter().map(said) {
        match out.last_mut() {
            Some(last) if last.starts_with("dart ") && step.starts_with("dart ") => {
                last.push_str(&step["dart".len()..]);
            }
            Some(last) if ["facings", "buttons"].contains(&step.as_str()) && *last == step => {}
            _ => out.push(step),
        }
    }
    out
}

/// Whether the steps of `some` are in `all`, in the same order.
fn within(some: &[String], all: &[String]) -> bool {
    let mut rest = all.iter();
    some.iter().all(|s| rest.any(|a| a == s))
}

#[test]
fn the_list_and_the_print_have_the_same_steps() {
    let mut seen: Vec<String> = Vec::new();
    let (mut single, mut nested, mut flounced) = (0, 0, 0);
    for (name, json) in documents() {
        for with in [
            With::Nothing,
            With::Facings,
            With::Band,
            With::Slit,
            With::Flounce,
            With::Buttons(CurveId::CENTRE_FRONT),
            With::Buttons(CurveId::CENTRE_BACK),
        ] {
            let mut lists = Vec::new();
            // As they are at three sizes and nested; the others at one, to keep the test short.
            let sizes = if with == With::Nothing {
                &SIZES[..]
            } else {
                &[44]
            };
            for &size in sizes {
                let what = format!("{name} {with:?} {size}");
                let mut engine = open(&json, size, with);
                let list = listed(&engine);
                lists.push(list.clone());
                flounced += usize::from(list.iter().any(|s| s == "flounce"));
                match printed(&mut engine, &[], Lang::En) {
                    Ok(said) => {
                        let print = opened(&said, Lang::En);
                        assert_eq!(list, print, "{what}: list, print\n{said:#?}");
                        single += 1;
                    }
                    Err(why) => assert_ne!(with, With::Nothing, "{what}: {why}"),
                }
            }
            for list in &lists {
                let kinds = list.iter().filter_map(|s| s.split(' ').next());
                seen.extend(kinds.map(str::to_owned));
                seen.extend(list.iter().filter(|s| s.starts_with("overlap")).cloned());
            }
            if with != With::Nothing {
                continue;
            }
            let said = printed(&mut open(&json, 44, with), &SIZES, Lang::En);
            let said = said.unwrap_or_else(|why| panic!("{name}: {why}"));
            let print = opened(&said, Lang::En);
            for (list, size) in lists.iter().zip(SIZES) {
                assert!(
                    within(list, &print),
                    "{name} {with:?} {size}: {list:?} in {print:?}"
                );
            }
            for step in &print {
                let some = lists.iter().any(|l| l.contains(step));
                assert!(some, "{name} {with:?}: {step} in no list");
            }
            nested += 1;
        }
    }
    println!("{single} prints of a size, {nested} nested, {flounced} with a flounce");
    assert!(flounced >= 20, "{flounced}");
    assert!(single >= 100 && nested >= 20, "{single} {nested}");
    for kind in [
        "dart", "sew", "zip", "fly", "band", "facings", "pocket", "slit", "hem", "buttons", "open",
        "bias", "waist", "flounce", "overlap", "elastic",
    ] {
        assert!(seen.iter().any(|s| s == kind), "no garment with {kind}");
    }
    // The two sides of the buttons, tacked before a waistband or a seam takes them as one.
    for at in ["overlap front", "overlap back", "overlap seam"] {
        assert!(seen.iter().any(|s| s == at), "no garment with {at}");
    }
}

/// The same steps on the table and on paper in both languages, of a size and nested, for the garment
/// `make` gives at a size; every list has the steps `with`.
fn same_in_both_languages(name: &str, make: impl Fn(u32) -> Engine, with: &[&str]) {
    for lang in [Lang::En, Lang::It] {
        let mut lists = Vec::new();
        for size in SIZES {
            let mut engine = make(size);
            let list = listed(&engine);
            for step in with {
                assert!(list.iter().any(|s| s == step), "{name}: {list:?}");
            }
            let said = printed(&mut engine, &[], lang).expect("a print");
            assert_eq!(
                list,
                opened(&said, lang),
                "{name} {size} {lang:?}: {said:#?}"
            );
            lists.push(list);
        }
        let said = printed(&mut make(44), &SIZES, lang).expect("a nested print");
        let print = opened(&said, lang);
        for (list, size) in lists.iter().zip(SIZES) {
            assert!(
                within(list, &print),
                "{name} {size} {lang:?}: {list:?} in {print:?}"
            );
        }
        for step in &print {
            let some = lists.iter().any(|l| l.contains(step));
            assert!(some, "{name} {lang:?}: {step} in no list");
        }
    }
}

/// The two garments with a flounce, one on the hem and one in a seam.
#[test]
fn a_flounce_has_the_same_steps_in_both_languages() {
    let mut garments = 0;
    for (name, json) in documents() {
        let volant = ["gonna-volant/project", "abito-volant/project"];
        if volant.iter().any(|n| name.contains(n)) {
            garments += 1;
            let make = |size| open(&json, size, With::Nothing);
            same_in_both_languages(&name, make, &["flounce"]);
        }
    }
    assert_eq!(garments, 2);
}

/// The two shirts with a collar and cuffs, which open or not; and the dress with a collar, whose
/// armholes have a strip on the bias.
#[test]
fn a_collar_and_cuffs_have_the_same_steps_in_both_languages() {
    for name in ["camicetta", "corpetto-manica-lunga"] {
        let make = |size| shirt(name, size, true);
        same_in_both_languages(name, make, &["facings", "collar", "cuff", "buttons"]);
    }
    let make = |size| {
        let mut engine = collared::load("abito-chemisier", size);
        collared::put(&mut engine);
        engine
    };
    let steps = ["facings", "collar", "bias the armholes", "buttons"];
    same_in_both_languages("abito-chemisier", make, &steps);
}

/// An elastic at a waist, with the other hems after it; one there and one in every hem, so that there is
/// no other; and in the sleeves of a shirt with its buttons, which come last.
#[test]
fn an_elastic_has_the_same_steps_in_both_languages() {
    type Case = (
        &'static str,
        &'static [(u32, f64)],
        usize,
        &'static [&'static str],
    );
    let cases: [Case; 4] = [
        ("gonna-guidata", &[(0, 25.0)], 1, &["elastic", "hem"]),
        ("pantaloni", &[(0, 25.0), (1, 10.0)], 2, &["elastic"]),
        ("pantaloni", &[(1, 10.0)], 1, &["elastic"]),
        (
            "camicetta",
            &[(11, 10.0)],
            1,
            &["elastic", "hem", "buttons"],
        ),
    ];
    for (name, on, count, with) in cases {
        let make = |size| {
            let mut engine = collared::load_plain(name, size);
            for &(curve, mm) in on {
                let (curve, mm, gesture) = (CurveId(curve), Some(mm), GestureId(7));
                engine.submit(Command::SetElastic { curve, mm, gesture });
                engine.submit(Command::EndGesture { gesture });
                assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
            }
            let list = listed(&engine);
            let own = list.iter().filter(|s| *s == "elastic").count();
            assert_eq!(own, count, "{name}: {list:?}");
            let hem = with.contains(&"hem");
            assert_eq!(list.iter().any(|s| s == "hem"), hem, "{name}: {list:?}");
            engine
        };
        same_in_both_languages(name, make, with);
    }
}
