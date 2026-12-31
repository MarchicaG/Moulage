//! What the cover says of getting into each reference garment and each example, in full, at size 42. The
//! words are those of the app (`entryLogic.ts`), so this is what the one who sews reads over the table as
//! well. A new sentence here is to be read as she would: does it say whether the garment goes on, and how?

#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::{Command, Engine, GestureId, Mode, Paper};

/// Half garments say nothing.
const SAID: [(&str, &str); 27] = [
    (
        "abito-chemisier/esempio.json",
        "It opens completely at the front.",
    ),
    (
        "abito-chemisier/project.json",
        "It opens completely at the front.",
    ),
    (
        "abito-lungo/project.json",
        "You step into it, feet first. Opening at the centre back, 55 cm.",
    ),
    (
        "abito-monospalla/project.json",
        "It does not go past the bust: the waist is 71 cm, and 88 cm are needed. It \
         needs an opening of 30 cm, from seam H into the seam next to it. Change this in \
         the app before you cut.",
    ),
    (
        "abito-volant/project.json",
        "You step into it, feet first. Opening at the centre back, 54 cm.",
    ),
    (
        "abito/project.json",
        "You step into it, feet first. Opening at the centre back, 54 cm.",
    ),
    (
        "camicetta/esempio.json",
        "It opens completely at the front.",
    ),
    (
        "camicetta/project.json",
        "It opens completely at the front.",
    ),
    ("camicia/project.json", "It opens completely at the front."),
    (
        "corpetto-manica-lunga/project.json",
        "It opens completely at the back.",
    ),
    (
        "corpetto-manica/project.json",
        "It opens completely at the back.",
    ),
    (
        "corpetto-manica/tracciata.json",
        "It opens completely at the back.",
    ),
    (
        "corpetto-piega/project.json",
        "It opens completely at the back.",
    ),
    ("corpetto/project.json", ""),
    (
        "gonna-elastico/project.json",
        "You step into it, feet first.",
    ),
    (
        "gonna-guidata/project.json",
        "You step into it, feet first. It goes on with little room to spare: with the \
         opening undone, at the hips the garment is 94 cm, for the 94 cm that go through \
         it. Opening at the centre back, 23 cm.",
    ),
    (
        "gonna-piega/esempio.json",
        "You step into it, feet first. Zip at the centre back, 25 cm.",
    ),
    (
        "gonna-piega/project.json",
        "You step into it, feet first. It goes on with little room to spare: with the \
         opening undone, at the hips the garment is 94 cm, for the 94 cm that go through \
         it. Opening at the centre back, 23 cm.",
    ),
    (
        "gonna-ruota/esempio.json",
        "You step into it, feet first. Zip at the centre back, 20 cm.",
    ),
    (
        "gonna-ruota/project.json",
        "You step into it, feet first. Opening at the centre back, 21 cm.",
    ),
    (
        "gonna-volant/project.json",
        "You step into it, feet first. It goes on with little room to spare: with the \
         opening undone, at the hips the garment is 94 cm, for the 94 cm that go through \
         it. Opening at the centre back, 23 cm.",
    ),
    ("gonna/project.json", ""),
    (
        "pantaloni-elastico/project.json",
        "You step into it, feet first.",
    ),
    (
        "pantaloni-patta/project.json",
        "You step into it, feet first. It is snug but it goes on, because the fabric \
         gives: with the opening undone, at the hips the garment is 93 cm, for the 94 cm \
         that go through it. Zip at the centre front, 16 cm.",
    ),
    (
        "pantaloni/esempio.json",
        "You step into it, feet first. It goes on with little room to spare: with the \
         opening undone, at the hips the garment is 95 cm, for the 94 cm that go through \
         it. Zip on the wearer's left, 18 cm.",
    ),
    (
        "pantaloni/project.json",
        "You step into it, feet first. Opening at the centre back, 23 cm.",
    ),
    (
        "tuta/project.json",
        "You step into it, feet first. Opening at the centre back, 56 cm.",
    ),
];

/// The text of the cover between the measures of the body and how to print.
fn said(name: &str) -> String {
    let golden = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/golden");
    let path = std::path::Path::new(golden).join(name);
    let json = std::fs::read_to_string(path).expect("a garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    let mode = Mode::Pattern;
    engine.submit(Command::SetMode { mode });
    let (size, gesture) = (42, GestureId(1));
    engine.submit(Command::ApplySize { size, gesture });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(Vec::new()),
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let text = pdf_read::read(&engine.take_export()).pages[0]
        .texts
        .join(" ");
    let (_, after) = text.split_once("not by the number.").expect("the body");
    let (said, _) = after.split_once("Print at 100%").expect("the scale");
    said.trim().to_owned()
}

#[test]
fn every_garment_says_how_it_goes_on() {
    let wrong = SAID.iter().filter_map(|(name, line)| {
        let now = said(name);
        (now != *line).then(|| format!("{name}: {now}"))
    });
    let wrong: Vec<String> = wrong.collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
