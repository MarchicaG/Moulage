//! The PDFs of the eight golden garments keep their bytes (M4-T29, criterion 6 of M4 and of
//! M5): `gonna`, `corpetto`, `gonna-piega`, `corpetto-piega`, `gonna-ruota`,
//! `corpetto-manica`, `abito` and `gonna-guidata` at the sizes 38, 44 and 54, exported on A4
//! tiles with their own document and no title, and read as an FNV-1a hash (64 bits) and a
//! length. The table [`PINNED`] was written from the engine before M4 (commit `fdd4367`, "M3
//! closed") and written again once, by M5-T08 (D114): the cover gained the fabric to buy and
//! the order of sewing, and the seams in two columns when one does not fit; every other
//! object of every file, the pages of the pieces first, kept its bytes (checked object by
//! object on the 48 PDFs of the eight garments at three sizes on A4 and A0). Written again
//! once by M5-T14: every cover says the fabric with its margin for the washing (D117), and
//! the covers of `gonna-piega`, `gonna-ruota`, `abito` and `gonna-guidata` the opening left
//! to put the garment on (D116); on the pages of the pieces of those four, one notch more
//! where the sewing of the centre back stops (two strokes added, nothing removed); every
//! other content stream kept its bytes (checked stream by stream on the same 48 PDFs). And
//! once more by the second round of M5-T14 (review M5-2): on those four, the notch of the
//! opening became its mark (a circle and "apertura", N1) on the pages of the pieces, and the
//! cover says the opening from the top (N1, N4); the other four kept every byte (checked
//! stream by stream on the 48 PDFs). Written again once for D152: the cutting line at the
//! acute corners, so that the cut edges of a seam end together; the box of a piece follows its
//! cutting line, so the pieces also move on the sheets (as many as before), and the fabric to
//! buy of `abito` is 10 cm less at 38 and 54. And once for D153: the sheets that only repeat
//! their neighbours are not printed, a name across two sheets moves onto one, the grain line
//! leaves the darts and the letters. And the three of `abito` alone for D154: the waist of its
//! bodice, sewn to the skirt, has the corners of a seam and not those of a hem (one sheet less
//! at 54, the boxes of the two pieces being narrower). And once for M8-T06: every cover says how
//! the garment is put on and how its borders are finished, and the seams that did not fit are on
//! a page of their own; every page of the pieces kept its bytes (checked stream by stream on
//! 104 PDFs: thirteen garments, three sizes and nested, on A4 and A0). And the six of
//! `gonna-piega` and `gonna-guidata` for D176: with bare shoulders over the head is just enough
//! at best, so the cover says "Si infila dai piedi. Passa giusto: ..." where it said "Si infila
//! dalla testa."; that line of the cover is the only difference, every other object kept its
//! bytes. And the eight of `corpetto-piega` at 38 and 44, `corpetto-manica` and `abito` for the
//! fabric to buy (2026-12-25): the pieces that lie beside those on the fold are no longer counted
//! under them, so the cover asks for less; that number is the only difference (checked line by
//! line on the eight PDFs). And the nine of `corpetto-piega`, `corpetto-manica` and `gonna-ruota`
//! for the strips that finish the borders (2026-12-25, D199): the fabric to buy has room for
//! them, 0.8 m for 0.6, 1 m for 0.8 and 1.5 m for 1.4; the line of the cover with that number is
//! the only one that differs (checked line by line on the 24 PDFs). And the eight at 54 for the
//! fuller flanks of the body from size 50 (D208): the patterns move with the body, those at 38
//! and 44 kept their bytes. A difference here means that something touched the print.
//!
//! The table [`PINNED`] is of the Italian prints, those of before the languages (M9): it went
//! through that milestone untouched, which is the proof that no Italian sentence changed. The
//! same garments in English are in [`PINNED_EN`], written once by M9-T12. Both were then written
//! again (2026-12-29) for the fuller sewing steps, the measures of the body and the cutting of the
//! strips: only the pages of instructions differ, every page of the pieces kept its bytes (checked
//! stream by stream on the 48 PDFs). And the six of each table with a sheet all inside a piece, B2
//! (`gonna`, `gonna-ruota`, `abito` and `gonna-guidata` at 54, `gonna-piega` and `gonna-guidata` at
//! 44): that sheet looked blank and now says, in grey, the name of the piece and that it is its
//! middle. And `gonna` and `corpetto`, drawn without the mirror, for the names of the centres: two
//! texts are new, and three lines that set the pen where a piece is drawn. Every other stream kept
//! its bytes. And the six of each table of `gonna-piega` and `gonna-guidata` for the words on how
//! the garment goes on ("Passa con poco spazio: ... deve passare su 86 cm" where it said "Passa
//! giusto: ... ne servono 86"): that sentence of the cover, with the size of its type, is the only
//! difference; every page of the pieces kept its bytes (checked object by object on the 12 PDFs).
//! And both tables whole (2026-12-29) for the words at the top of a sheet, which move where a line
//! or a word of the pieces is under them or within 2 mm, for the notes of the cover that break within
//! its margin, and, for `abito` at 54 and `gonna-guidata` at 38, for the sentence that says where to
//! clip a curved seam: nothing else differs (checked line by line on the 48 PDFs).
//! And both tables whole once more (2026-12-30) for the instructions alone: the order of the seams
//! that meet, the thread and the stitch, the button of the waistband, the hooks and the elastic to
//! buy. Every sheet of the pieces kept its bytes (checked stream by stream on the 48 PDFs).
//! And both tables whole (2026-12-29) for the reading of the sheets: the names of the pieces clear
//! of letters and marks, the words at the top of a sheet beside the cross, the grain line off the
//! symbol of the fold. The cutting lines are the same (checked stroke by stroke on the 48 PDFs).
//! And those (2026-12-30) that take fewer sheets with the pieces in the holes of each other: the
//! pieces are at another place, and what is written goes by the sheets; their lines are the same.
//! And the nine of each table of `abito`, `gonna-piega` and `gonna-guidata` (2026-12-31) for the words
//! on how the garment goes on: a dress with a zip down to the hips is stepped into, and a girth is said
//! with the opening undone. One to three lines of the cover differ, nothing else (checked object by
//! object on the 48 PDFs).
//!
//! With `MOU_PDF_PRINT=1` the test prints the table instead of checking it. The test needs no
//! GPU. The float arithmetic is that of the machine: a table is the same on the same CPU
//! family (the print is f64 and does not use fused operations beyond what Rust guarantees),
//! so the test compares only on macOS arm64 and skips elsewhere with a message
//! (`MOU_PDF_FORCE=1` compares anyway). A PDF that differs is written to `target/pdf_bytes/`
//! and the first difference against the last PDF that matched (`*.ok.pdf`) is reported.

use mou_core::{Command, Document, Engine, Lang, Mode, Paper};

const SIZES: [u32; 3] = [38, 44, 54];
const GARMENTS: [&str; 8] = [
    "gonna",
    "corpetto",
    "gonna-piega",
    "corpetto-piega",
    "gonna-ruota",
    "corpetto-manica",
    "abito",
    "gonna-guidata",
];

/// `(garment, size, length, FNV-1a 64)` of a PDF on A4 tiles.
type Pin = (&'static str, u32, usize, u64);

/// The prints in Italian.
const PINNED: &[Pin] = &[
    ("gonna", 38, 36665, 0x3814_9b12_be7d_b8cd),
    ("gonna", 44, 43526, 0xd7a8_2d30_ac7d_a0d3),
    ("gonna", 54, 51955, 0x4c86_b299_258c_aa11),
    ("corpetto", 38, 32497, 0x33e0_0f39_5458_f8d5),
    ("corpetto", 44, 31796, 0x9f27_b01e_6844_61c5),
    ("corpetto", 54, 37774, 0xa2e4_bfa7_8b32_abfd),
    ("gonna-piega", 38, 42429, 0xe6ff_ff16_63d5_3984),
    ("gonna-piega", 44, 48083, 0xec32_13d8_253f_5c00),
    ("gonna-piega", 54, 58640, 0xad19_656a_a286_0534),
    ("corpetto-piega", 38, 34291, 0x7343_a982_43b3_ec09),
    ("corpetto-piega", 44, 34337, 0x9e99_86ff_d964_8b59),
    ("corpetto-piega", 54, 39128, 0x9379_cdd8_602f_78eb),
    ("gonna-ruota", 38, 52575, 0xba8c_79d7_c2dd_d252),
    ("gonna-ruota", 44, 61742, 0xf137_a80a_c8ce_bfce),
    ("gonna-ruota", 54, 70116, 0x46ba_1d08_ae59_b2fc),
    ("corpetto-manica", 38, 68344, 0xdb50_10b9_b08b_5444),
    ("corpetto-manica", 44, 76224, 0x5d1d_aa8e_5e08_f30f),
    ("corpetto-manica", 54, 80982, 0x762f_f860_31ce_9329),
    ("abito", 38, 79799, 0xce83_3d6e_807e_b01e),
    ("abito", 44, 94148, 0x4277_8afa_fb9c_34bc),
    ("abito", 54, 103_505, 0xd0b0_8834_8d0b_0d2b),
    ("gonna-guidata", 38, 40641, 0x8b2a_01b2_4fae_9f94),
    ("gonna-guidata", 44, 45062, 0x1245_b387_9632_58c3),
    ("gonna-guidata", 54, 51491, 0x7541_194c_567d_5c6e),
];

/// The prints in English.
const PINNED_EN: &[Pin] = &[
    ("gonna", 38, 37072, 0x810a_f077_4d9a_d2d1),
    ("gonna", 44, 43928, 0xf888_71fb_7f41_1791),
    ("gonna", 54, 52344, 0xd74c_557b_1277_0606),
    ("corpetto", 38, 32452, 0x0976_9173_8d5f_3ae3),
    ("corpetto", 44, 31749, 0x0719_bf8d_6205_2598),
    ("corpetto", 54, 37722, 0xae08_7f90_d8f6_1c1d),
    ("gonna-piega", 38, 42497, 0x746f_536c_e673_37bf),
    ("gonna-piega", 44, 48133, 0x031b_7f50_7b22_fd5a),
    ("gonna-piega", 54, 58684, 0x6e7a_ef0f_0fc1_8ad6),
    ("corpetto-piega", 38, 34410, 0x0607_52d1_23b2_1008),
    ("corpetto-piega", 44, 34459, 0x878e_2f9f_8f4b_69a6),
    ("corpetto-piega", 54, 39246, 0xc8bb_23a8_db7a_8f1a),
    ("gonna-ruota", 38, 52591, 0x1c98_e7d8_844a_d8f3),
    ("gonna-ruota", 44, 61758, 0xd747_02c3_f57c_16f3),
    ("gonna-ruota", 54, 70121, 0xeef3_d098_1a84_0df1),
    ("corpetto-manica", 38, 68361, 0x8302_d6e3_e76a_5a0b),
    ("corpetto-manica", 44, 76242, 0x4e97_3878_c358_27d5),
    ("corpetto-manica", 54, 80996, 0x0a2e_192e_669c_d9f0),
    ("abito", 38, 79747, 0x1bd0_119d_cc31_a399),
    ("abito", 44, 94506, 0x78f5_10c5_e373_9dfd),
    ("abito", 54, 103_432, 0xf60c_dfad_6306_e9bd),
    ("gonna-guidata", 38, 40717, 0x844a_244d_e341_6c86),
    ("gonna-guidata", 44, 45141, 0xef38_3c6e_6106_f3cb),
    ("gonna-guidata", 54, 51795, 0xf816_e196_c4b3_7b23),
];

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A length as it is written in the tables: `_` before the thousands from six digits on.
fn grouped(len: usize) -> String {
    if len < 100_000 {
        return len.to_string();
    }
    format!("{}_{:03}", len / 1000, len % 1000)
}

/// A hash as it is written in the tables: `_` every four digits.
fn literal(hash: u64) -> String {
    let part = |k: u32| (hash >> (16 * k)) & 0xffff;
    let [a, b, c, d] = [3, 2, 1, 0].map(part);
    format!("0x{a:04x}_{b:04x}_{c:04x}_{d:04x}")
}

fn pdf(name: &str, size: u32, lang: Lang) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    // Only the document: a check that the file is one.
    serde_json::from_str::<Document>(&json).expect("a document");
    let mut engine = Engine::new();
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size,
        gesture: mou_core::GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{name}");
    engine.submit(Command::PreviewPrint {
        paper: Some(Paper::A4),
        sizes: Box::default(),
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{name}");
    let _ = engine.write_update_json();
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    assert!(json.contains("exportReady"), "{name} {size}: {json}");
    let bytes = engine.take_export();
    assert!(bytes.starts_with(b"%PDF-"), "{name} {size}");
    bytes
}

/// Where the PDFs are kept: `target/pdf_bytes/`. A PDF that matches the table is written as
/// `<name>-<size>.ok.pdf`; one that does not, as `<name>-<size>.pdf`, next to the last good one.
/// The English ones have `-en` after the size.
fn keep_dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pdf_bytes");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// The first place where two files differ: the byte, and the line (PDF is mostly text).
fn first_difference(good: &[u8], bad: &[u8]) -> String {
    let at = good
        .iter()
        .zip(bad)
        .position(|(a, b)| a != b)
        .unwrap_or(good.len().min(bad.len()));
    let line_of = |bytes: &[u8]| {
        let start = bytes[..at.min(bytes.len())]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        let end = bytes[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |i| start + i);
        let line = bytes[..start].split(|&b| b == b'\n').count();
        format!(
            "line {line}: {}",
            String::from_utf8_lossy(&bytes[start..end])
        )
    };
    format!(
        "first difference at byte {at} (lengths {} and {})\n  last good  {}\n  now        {}",
        good.len(),
        bad.len(),
        line_of(good),
        line_of(bad)
    )
}

#[test]
fn the_pdfs_of_the_eight_golden_garments_keep_their_bytes() {
    keep_their_bytes(Lang::It, PINNED, "");
}

#[test]
fn the_english_pdfs_keep_their_bytes() {
    keep_their_bytes(Lang::En, PINNED_EN, "-en");
}

fn keep_their_bytes(lang: Lang, pinned: &[Pin], tag: &str) {
    // The table was written on macOS arm64 and the float arithmetic is the machine's: on
    // another CPU or libm a different byte is no regression. There the test says so and stops.
    if !cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && std::env::var_os("MOU_PDF_PRINT").is_none()
        && std::env::var_os("MOU_PDF_FORCE").is_none()
    {
        eprintln!(
            "pdf_bytes skipped: the hashes are those of macOS arm64 (set MOU_PDF_FORCE=1 to \
             compare anyway)"
        );
        return;
    }
    let print = std::env::var_os("MOU_PDF_PRINT").is_some();
    let dir = keep_dir();
    let mut wrong = Vec::new();
    for name in GARMENTS {
        for size in SIZES {
            let bytes = pdf(name, size, lang);
            let (len, hash) = (bytes.len(), fnv(&bytes));
            if print {
                println!(
                    "    (\"{name}\", {size}, {}, {}),",
                    grouped(len),
                    literal(hash)
                );
            } else if pinned.contains(&(name, size, len, hash)) {
                let _ = std::fs::write(dir.join(format!("{name}-{size}{tag}.ok.pdf")), &bytes);
            } else {
                let bad = dir.join(format!("{name}-{size}{tag}.pdf"));
                let _ = std::fs::write(&bad, &bytes);
                let mut what = format!(
                    "{name} {size}: {len} bytes, {}, written to {}",
                    literal(hash),
                    bad.display()
                );
                if let Ok(good) = std::fs::read(dir.join(format!("{name}-{size}{tag}.ok.pdf"))) {
                    what.push_str("\n  ");
                    what.push_str(&first_difference(&good, &bytes));
                } else {
                    what.push_str("\n  (no earlier good PDF in target/pdf_bytes to compare)");
                }
                wrong.push(what);
            }
        }
    }
    assert!(wrong.is_empty(), "the print changed:\n{}", wrong.join("\n"));
}
