//! Whether one can get into each garment of `tests/golden/`, at the nine sizes: the verdicts
//! expected of the check of M8-T04, reckoned by hand **before** its code (M8-T03,
//! `docs/plans/M8.md` §3.1). Here only the numbers they start from are measured: the rings of
//! free border ([`mou_pattern::rings`]), the waist seams, the lines of the hips, the opening of
//! D116 and the girths of the body ([`mou_mesh::body::passage`]). The verdicts are data
//! ([`GARMENTS`]) whose arithmetic is checked; then `mou_core::scene::entry` has to give the
//! same ([`the_check_says_what_the_table_says`]).
//!
//! What was changed since, with the check in hand: the border over
//! the head and one shoulder (`abito-monospalla`) is no count: there is no measure of it. The
//! hips of the flared skirts are reckoned from the waist.
//!
//! # The reckoning
//!
//! - **By the feet**: what is above the hips must let the hips through; a leg, the foot.
//! - **Over the head**: the neckline must let the head through, what is below the bust the
//!   bust. Not with legs joined at the fork. All of it goes over the shoulders first
//!   ([`SHOULDERS`]): with 20 mm of room or less it is just enough, 74 short it is shut, and a skirt,
//!   which takes both arms at once, is just enough at best. Then the feet are named if they are
//!   as good, and always where the neckline opens: a dress with a zip down to the hips is stepped into.
//! - **Sleeves**: the hem lets the hand through, whichever the way.
//! - A border or a section an opening goes across asks for nothing ([`Way::Undone`]: all of
//!   them are open, the garment is put on like a jacket).
//! - Room = girth of the garment − what goes through (the larger of the body and the adult
//!   woman of ANSUR II). Under −10 mm: no. From −10 to +20: just. More: yes.
//! - The verdict of a way is that of its tightest place.
//!
//! What is the girth of a place, mm:
//!
//! - a border: its ring, as sewn; a waist: its seam, or its ring where it is a border;
//! - the hips of a straight skirt: the line of the hem as traced, which is that of the hips
//!   (the hem is 400 mm below). The same number as the hips of the body: there is no ease;
//! - the other hips are **reckoned**, no edge is there ([`Count::reckoned`]). Trousers follow
//!   the body at 10 mm: hips + 2π · 10. A flared skirt is a cone: the girth of its
//!   waist, plus the fan of the whole skirt (180° or 152°, in radians) times how much lower the
//!   hips are along the centre back (the opening of D116 on `gonna-ruota`). M8-T03 started the
//!   cone at the line traced 40 mm below the waist; but the pattern opens from the waist, and
//!   measured there it says the same as this ([`a_fan_is_as_wide_as_the_pattern`]).
//!
//! # Where the verdict is not obvious
//!
//! Each garment says it in [`Garment::doubt`], with the other reading. No doubt turns a "no"
//! into a "yes" or back.

#[allow(dead_code)]
#[path = "common/entry_garment.rs"]
mod entry_garment;
#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use std::collections::BTreeSet;
use std::path::PathBuf;

use entry_garment::EntryGarment;
use glam::DVec2;
use mou_core::Engine;
use mou_core::scene::entry::{self, EntryOpenings, OpenSide, Silence};
use mou_mesh::body::passage::{ADULT_FOOT_MM, ADULT_HAND_MM, ADULT_HEAD_MM};
use mou_mesh::body::{PassageWorkspace, passage_girths};
use mou_pattern::rings::{Crossing, RingPiece, Rings, rings};
use mou_pattern::seams::SeamKind;
use sim_garment::{Pieces, garment};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// A girth at each of [`SIZES`], mm.
type Sizes = [f64; 9];

/// Under this room, mm, one cannot get in; up to the other it is just enough (M8 §3.1, both to
/// be confirmed on cloth).
const NO_MM: f64 = -10.0;
const JUST_MM: f64 = 20.0;

/// The lengths below are rounded to 0.1 mm, and one is given to all the garments traced alike:
/// the waists without ease are up to 0.8 mm apart.
const LEN_TOL_MM: f64 = 1.0;
/// The openings are rounded to 1 mm.
const OPENING_TOL_MM: f64 = 0.6;

// What goes through: the body at each size, or a woman where the body is smaller.
/// Bust of the body.
const BUST: Sizes = [
    800.0, 840.0, 880.0, 920.0, 960.0, 1020.0, 1060.0, 1100.0, 1140.0,
];
/// Hips of the body.
const HIPS: Sizes = [
    860.0, 900.0, 940.0, 980.0, 1020.0, 1080.0, 1120.0, 1160.0, 1200.0,
];
/// Shoulders, by hand: 591.1 + 0.4616 times the bust; at 52 and 54 the body has more.
const SHOULDERS: Sizes = [
    960.4, 978.8, 997.3, 1015.8, 1034.2, 1061.9, 1080.4, 1108.6, 1141.5,
];
const HEAD: Sizes = [ADULT_HEAD_MM; 9];
const HAND: Sizes = [ADULT_HAND_MM; 9];
const FOOT: Sizes = [ADULT_FOOT_MM; 9];

// The parts several garments share, by the ease they are traced with (0, 5, 10 mm).
/// Neckline of the bodice, without ease.
const NECK_0: Sizes = [
    360.9, 369.4, 374.8, 376.9, 379.1, 380.9, 382.2, 383.5, 384.9,
];
/// With 5 mm.
const NECK_5: Sizes = [
    386.0, 394.3, 399.5, 401.3, 403.1, 404.6, 405.6, 406.7, 407.7,
];
/// With 10 mm.
const NECK_10: Sizes = [
    411.8, 419.8, 424.7, 426.2, 427.7, 429.0, 429.8, 430.5, 431.3,
];
/// Armhole without a sleeve, without ease.
const ARM_0: Sizes = [
    313.3, 342.3, 366.3, 379.7, 393.8, 414.8, 423.4, 426.7, 430.2,
];
/// With 5 mm.
const ARM_5: Sizes = [
    338.5, 367.9, 391.7, 405.0, 418.7, 438.0, 446.1, 448.7, 451.4,
];
/// With 10 mm.
const ARM_10: Sizes = [
    359.3, 388.5, 411.7, 424.3, 437.6, 455.3, 462.9, 465.2, 466.6,
];
/// Waist, without ease: that of the body.
const WAIST_0: Sizes = [
    600.5, 640.5, 680.8, 720.7, 760.8, 821.6, 861.4, 901.6, 941.4,
];
/// With 5 mm: 2π · 5 = 31 mm more.
const WAIST_5: Sizes = [
    631.6, 671.6, 712.0, 751.8, 791.6, 852.0, 891.8, 932.0, 972.0,
];
/// With 10 mm: 63 mm more.
const WAIST_10: Sizes = [
    662.6, 702.8, 743.2, 782.8, 822.6, 882.6, 922.2, 962.6, 1002.6,
];
/// With 10 mm, held at the waist (D191): 5 mm more.
const WAIST_HELD: Sizes = [
    605.5, 645.5, 685.8, 725.7, 765.8, 826.6, 866.4, 906.6, 946.4,
];
/// A waist with an elastic (M11): the widest of the trunk under it, some 35 mm more than the hips, and 40 mm.
const PULLED_ON: Sizes = [
    931.2, 971.0, 1013.6, 1055.6, 1097.7, 1161.0, 1202.1, 1242.0, 1282.0,
];
/// The same on trousers: the corner of the front is rounded, which takes 1 mm.
const PULLED_ON_LEGS: Sizes = [
    930.2, 969.9, 1012.5, 1054.4, 1096.4, 1159.7, 1200.7, 1240.6, 1280.7,
];
/// Hem of a leg.
const LEG: Sizes = [
    381.8, 397.3, 410.6, 417.4, 424.2, 434.9, 438.2, 438.4, 438.7,
];
/// Hem of the long sleeve.
const CUFF: Sizes = [
    241.4, 241.0, 241.0, 241.2, 241.3, 241.4, 241.5, 241.5, 241.5,
];
/// The cuff of the shirt: the end of that sleeve 60 mm further up, not opened.
const SHIRT_CUFF: Sizes = [
    215.9, 221.9, 228.2, 232.4, 236.6, 242.7, 244.6, 244.6, 244.5,
];
/// Hem of the puffed sleeve, gathered.
const PUFF: Sizes = [
    287.5, 297.8, 311.5, 322.5, 333.5, 349.9, 354.7, 354.7, 354.7,
];
/// Line of the hips of `gonna-piega`.
const HIP_PIEGA: Sizes = [
    862.0, 901.0, 941.0, 981.0, 1021.2, 1082.2, 1122.4, 1162.4, 1202.4,
];
/// Line of the hips of `gonna-guidata`.
const HIP_GUIDATA: Sizes = [
    861.6, 901.0, 940.8, 980.8, 1021.0, 1081.4, 1121.6, 1161.6, 1201.6,
];
/// Reckoned: hips + 2π · 10.
const HIP_10: Sizes = [
    923.0, 963.0, 1003.0, 1043.0, 1083.0, 1143.0, 1183.0, 1223.0, 1263.0,
];
/// Reckoned: the cone of `gonna-ruota`, 600 + π · 211 at size 38.
const HIP_RUOTA: Sizes = [
    1263.0, 1303.0, 1341.0, 1377.0, 1417.0, 1475.0, 1512.0, 1555.0, 1595.0,
];
/// Reckoned: the cone of `abito`, 632 + π · 211 at size 38.
const HIP_ABITO: Sizes = [
    1294.0, 1334.0, 1372.0, 1408.0, 1448.0, 1505.0, 1542.0, 1585.0, 1625.0,
];
/// Reckoned: the cone of `abito-lungo`, 663 + 2.65 · 211 at size 38.
const HIP_LUNGO: Sizes = [
    1222.0, 1263.0, 1300.0, 1337.0, 1377.0, 1434.0, 1471.0, 1514.0, 1554.0,
];

/// The section that lets the hips through least where `pantaloni-patta` opens 160 mm at the centre
/// front: at the stop of the fly or a little above, 50 mm over the line of the hips. The garment
/// is there the body and 10 mm all round ([`the_fly_ends_where_the_hips_just_pass`]).
const FLY: Sizes = [
    857.0, 894.9, 934.1, 973.6, 1013.7, 1074.0, 1114.4, 1155.4, 1197.4,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Yes,
    Just,
    No,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Feet,
    Head,
    /// Open from border to border: neither.
    Undone,
    /// The same in front, as a shirt.
    UndoneFront,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Neckline,
    Waist,
    Hips,
    Leg,
    Sleeve,
}

/// One place on the way in, at the nine sizes.
#[derive(Debug, Clone, Copy)]
struct Count {
    at: Place,
    need: Sizes,
    have: Sizes,
    /// `have` is reckoned from the shape, not read on an edge: to within some cm.
    reckoned: bool,
}

const fn read(at: Place, need: Sizes, have: Sizes) -> Count {
    Count {
        at,
        need,
        have,
        reckoned: false,
    }
}

const fn reckoned(at: Place, need: Sizes, have: Sizes) -> Count {
    Count {
        reckoned: true,
        ..read(at, need, have)
    }
}

/// What the check has to answer: the same at the nine sizes, but for the tightest place, which
/// is the one of `counts` with the least room.
#[derive(Debug, Clone, Copy)]
struct Answer {
    verdict: Verdict,
    way: Way,
    counts: &'static [Count],
}

#[derive(Debug)]
struct Garment {
    name: &'static str,
    /// Its rings as [`rings`] lists them, as sewn.
    rings: &'static [Sizes],
    /// The line of its waist where that is a seam, and the length round the body.
    waist_seam: Option<(u32, Sizes)>,
    /// The line of its hem as traced, before the hem goes down, and the length round the body.
    traced_hem: Option<(u32, Sizes)>,
    /// The whole length of the opening at the centre back (D116), if it finds one.
    opening: Option<Sizes>,
    /// A centre is left open from border to border.
    open_centre: bool,
    /// With every seam sewn and every centre closed.
    shut: Answer,
    /// As the program has it today: with its opening, or its open centre.
    worn: Answer,
    /// Where another answer can be defended: which, and why this one.
    doubt: &'static str,
}

/// Half garments, with the mirror off: no verdict.
const HALVES: [&str; 2] = ["corpetto", "gonna"];

/// Shut, by the feet the neckline would have to let the hips through: 386 against 860. Open to
/// the hips, what is left is the skirt.
const ABITO: Garment = Garment {
    name: "abito",
    rings: &[
        NECK_5,
        ARM_5,
        ARM_5,
        [
            2328.5, 2366.2, 2404.9, 2444.0, 2483.8, 2544.9, 2584.2, 2623.8, 2663.6,
        ],
    ],
    waist_seam: Some((4, WAIST_5)),
    traced_hem: Some((
        11,
        [
            641.6, 686.4, 736.2, 783.6, 830.6, 901.4, 941.6, 977.6, 1013.8,
        ],
    )),
    opening: Some([
        542.0, 544.0, 545.0, 545.0, 546.0, 547.0, 548.0, 549.0, 550.0,
    ]),
    open_centre: false,
    shut: Answer {
        verdict: Verdict::No,
        way: Way::Head,
        counts: &[
            read(Place::Neckline, HEAD, NECK_5),
            read(Place::Waist, BUST, WAIST_5),
        ],
    },
    worn: Answer {
        verdict: Verdict::Yes,
        way: Way::Feet,
        counts: &[reckoned(Place::Hips, HIPS, HIP_ABITO)],
    },
    doubt: "Which place to name when it is shut: neckline and waist are short by nearly as much (175 and 168 mm at 38, 153 and 168 at 54), and the tightest changes with the size. With the zip either way is good: by the feet, as one steps into a dress that opens down to the hips.",
};

/// Hem of `gonna-guidata`.
const GUIDATA_HEM: Sizes = [
    1315.2, 1410.2, 1491.3, 1550.4, 1609.3, 1694.5, 1738.5, 1766.4, 1792.3,
];

/// The way into a garment with an elastic at the waist.
const PULLED: Answer = Answer {
    verdict: Verdict::Yes,
    way: Way::Feet,
    counts: &[read(Place::Waist, HIPS, PULLED_ON)],
};

/// The waist is some 260 mm short of the hips. The opening ends at the line of the hips, which has
/// to let them through.
const GONNA_GUIDATA: Garment = Garment {
    name: "gonna-guidata",
    rings: &[GUIDATA_HEM, WAIST_0],
    waist_seam: None,
    traced_hem: Some((1, HIP_GUIDATA)),
    opening: Some([
        226.0, 227.0, 227.0, 227.0, 226.0, 225.0, 224.0, 222.0, 221.0,
    ]),
    open_centre: false,
    shut: Answer {
        verdict: Verdict::No,
        way: Way::Feet,
        counts: &[read(Place::Waist, HIPS, WAIST_0)],
    },
    worn: Answer {
        verdict: Verdict::Just,
        way: Way::Feet,
        counts: &[read(Place::Hips, HIPS, HIP_GUIDATA)],
    },
    doubt: "Which way to name: by the feet, as one puts on a skirt, the hips have 1 to 2 mm of room because the skirt has no ease, as at rest: `Just` by the rule. Over the head they let the bust through, but the shoulders have 98 mm too many at 38 and 60 to spare at 54, with both arms still to go in: no better, so the feet.",
};

const GARMENTS: [Garment; 19] = [
    ABITO,
    GONNA_GUIDATA,
    // The two with a cascading flounce (M8): it hangs from the garment and closes nothing, so the
    // borders are as long as without it and the way in is the same.
    Garment {
        name: "abito-volant",
        ..ABITO
    },
    Garment {
        name: "gonna-volant",
        ..GONNA_GUIDATA
    },
    // The two pulled on by an elastic at the waist (M11): it opens for the hips by itself, so they go on
    // with nothing open.
    Garment {
        name: "gonna-elastico",
        rings: &[GUIDATA_HEM, PULLED_ON],
        opening: None,
        shut: PULLED,
        worn: PULLED,
        doubt: "",
        ..GONNA_GUIDATA
    },
    Garment {
        name: "pantaloni-elastico",
        rings: &[LEG, LEG, PULLED_ON_LEGS],
        waist_seam: None,
        traced_hem: None,
        opening: None,
        open_centre: false,
        shut: PULLED,
        worn: PULLED,
        doubt: "",
    },
    // `corpetto-manica`, buttoned in front with the back on the fold (M8).
    Garment {
        name: "camicetta",
        rings: &[NECK_10, WAIST_10, PUFF, PUFF],
        waist_seam: None,
        traced_hem: None,
        opening: None,
        open_centre: true,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Head,
            counts: &[
                read(Place::Neckline, HEAD, NECK_10),
                read(Place::Waist, BUST, WAIST_10),
            ],
        },
        worn: Answer {
            verdict: Verdict::Yes,
            way: Way::UndoneFront,
            counts: &[read(Place::Sleeve, HAND, PUFF)],
        },
        doubt: "",
    },
    // Buttoned in front, with a cuff the hand passes (M10).
    Garment {
        name: "camicia",
        rings: &[
            NECK_10,
            [
                1004.1, 1051.0, 1095.0, 1133.0, 1174.0, 1210.0, 1247.0, 1276.0, 1304.0,
            ],
            SHIRT_CUFF,
            SHIRT_CUFF,
        ],
        waist_seam: None,
        traced_hem: Some((4, WAIST_10)),
        opening: None,
        open_centre: true,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Head,
            counts: &[read(Place::Neckline, HEAD, NECK_10)],
        },
        worn: Answer {
            verdict: Verdict::Yes,
            way: Way::UndoneFront,
            counts: &[read(Place::Sleeve, HAND, SHIRT_CUFF)],
        },
        doubt: "",
    },
    // `abito` buttoned in front from the neck to the hem (M8).
    Garment {
        name: "abito-chemisier",
        rings: &[
            NECK_5,
            ARM_5,
            ARM_5,
            [
                2328.5, 2366.2, 2404.9, 2444.0, 2483.8, 2544.9, 2584.2, 2623.8, 2663.6,
            ],
        ],
        waist_seam: Some((4, WAIST_5)),
        traced_hem: Some((
            11,
            [
                641.6, 686.4, 736.2, 783.6, 830.6, 901.4, 941.6, 977.6, 1013.8,
            ],
        )),
        opening: None,
        open_centre: true,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Head,
            counts: &[
                read(Place::Neckline, HEAD, NECK_5),
                read(Place::Waist, BUST, WAIST_5),
            ],
        },
        worn: Answer {
            verdict: Verdict::Yes,
            way: Way::UndoneFront,
            counts: &[],
        },
        doubt: "",
    },
    // As `abito`, with sleeves.
    Garment {
        name: "abito-lungo",
        rings: &[
            NECK_10,
            [
                2887.9, 2926.8, 2966.4, 3006.1, 3046.2, 3107.4, 3146.6, 3186.4, 3225.3,
            ],
            CUFF,
            CUFF,
        ],
        waist_seam: Some((4, WAIST_10)),
        traced_hem: Some((
            11,
            [
                672.2, 717.4, 767.0, 814.4, 861.2, 931.8, 972.0, 1008.0, 1044.4,
            ],
        )),
        opening: Some([
            544.0, 546.0, 547.0, 547.0, 548.0, 549.0, 550.0, 550.0, 551.0,
        ]),
        open_centre: false,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Head,
            counts: &[
                read(Place::Neckline, HEAD, NECK_10),
                read(Place::Waist, BUST, WAIST_10),
                read(Place::Sleeve, HAND, CUFF),
            ],
        },
        worn: Answer {
            verdict: Verdict::Yes,
            way: Way::Feet,
            counts: &[
                reckoned(Place::Hips, HIPS, HIP_LUNGO),
                read(Place::Sleeve, HAND, CUFF),
            ],
        },
        doubt: "Which place to name when it is shut: neckline and waist are short by nearly as much (149 and 137 mm at 38, 130 and 137 at 54), and the tightest changes with the size. The sleeve has 54 mm over the knuckles, but nothing over the 241 mm of the hand of the body with the thumb out: `Just` if the thumb counts.",
    },
    // No centre, so no opening. The waist is 168 mm short at every size. By the feet it is worse:
    // the hips are 60 mm more than the bust.
    // Its ease is held at the bust: the armhole and the top border are those without.
    Garment {
        name: "abito-monospalla",
        rings: &[
            ARM_0,
            [
                684.1, 715.6, 746.1, 774.6, 800.2, 832.5, 854.0, 870.4, 888.2,
            ],
            [
                1952.0, 1988.8, 2027.6, 2067.7, 2108.0, 2170.0, 2209.7, 2249.0, 2287.3,
            ],
        ],
        waist_seam: Some((4, WAIST_5)),
        traced_hem: None,
        opening: None,
        open_centre: false,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Head,
            counts: &[read(Place::Waist, BUST, WAIST_5)],
        },
        worn: Answer {
            verdict: Verdict::No,
            way: Way::Head,
            counts: &[read(Place::Waist, BUST, WAIST_5)],
        },
        doubt: "The top border goes over the head and one shoulder, not the head alone; there is no measure of that, so it is not a count and never gives a `No`: the check notes it (`one_shoulder`).",
    },
    // The centre back is open: only the sleeves are left.
    Garment {
        name: "corpetto-manica",
        rings: &[NECK_10, WAIST_10, PUFF, PUFF],
        waist_seam: None,
        traced_hem: None,
        opening: None,
        open_centre: true,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Head,
            counts: &[
                read(Place::Neckline, HEAD, NECK_10),
                read(Place::Waist, BUST, WAIST_10),
                read(Place::Sleeve, HAND, PUFF),
            ],
        },
        worn: Answer {
            verdict: Verdict::Yes,
            way: Way::Undone,
            counts: &[read(Place::Sleeve, HAND, PUFF)],
        },
        doubt: "Which way to name: the centre back is open from the neckline to the waist, so neither way asks for anything. Not `Head`, though its neckline is the one that would stop it: one says it opens at the back.",
    },
    Garment {
        name: "corpetto-manica-lunga",
        rings: &[NECK_10, WAIST_10, CUFF, CUFF],
        waist_seam: None,
        traced_hem: None,
        opening: None,
        open_centre: true,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Head,
            counts: &[
                read(Place::Neckline, HEAD, NECK_10),
                read(Place::Waist, BUST, WAIST_10),
                read(Place::Sleeve, HAND, CUFF),
            ],
        },
        worn: Answer {
            verdict: Verdict::Yes,
            way: Way::Undone,
            counts: &[read(Place::Sleeve, HAND, CUFF)],
        },
        doubt: "Which way to name: the centre back is open from the neckline to the waist, so neither way asks for anything. Not `Head`, though its neckline is the one that would stop it: one says it opens at the back. The sleeve is that of `abito-lungo`: `Just` if the thumb counts.",
    },
    // Nothing left to pass.
    Garment {
        name: "corpetto-piega",
        rings: &[NECK_0, WAIST_0, ARM_0, ARM_0],
        waist_seam: None,
        traced_hem: None,
        opening: None,
        open_centre: true,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Head,
            counts: &[
                read(Place::Neckline, HEAD, NECK_0),
                read(Place::Waist, BUST, WAIST_0),
            ],
        },
        worn: Answer {
            verdict: Verdict::Yes,
            way: Way::Undone,
            counts: &[],
        },
        doubt: "Which way to name: the centre back is open from the neckline to the waist, so neither way asks for anything. Not `Head`, though its neckline is the one that would stop it: one says it opens at the back.",
    },
    // As `gonna-guidata`.
    Garment {
        name: "gonna-piega",
        rings: &[
            [
                1260.4, 1351.9, 1429.9, 1496.0, 1561.8, 1656.0, 1701.6, 1734.7, 1764.5,
            ],
            WAIST_0,
        ],
        waist_seam: None,
        traced_hem: Some((1, HIP_PIEGA)),
        opening: Some([
            226.0, 227.0, 227.0, 227.0, 226.0, 225.0, 224.0, 222.0, 221.0,
        ]),
        open_centre: false,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Feet,
            counts: &[read(Place::Waist, HIPS, WAIST_0)],
        },
        worn: Answer {
            verdict: Verdict::Just,
            way: Way::Feet,
            counts: &[read(Place::Hips, HIPS, HIP_PIEGA)],
        },
        doubt: "Which way to name: by the feet, as one puts on a skirt, the hips have 1 to 2 mm of room because the skirt has no ease, as at rest: `Just` by the rule. Over the head they let the bust through, but the shoulders have 98 mm too many at 38 and 60 to spare at 54, with both arms still to go in: no better, so the feet.",
    },
    Garment {
        name: "gonna-ruota",
        rings: &[
            [
                2301.5, 2338.0, 2376.1, 2415.1, 2454.8, 2515.8, 2555.3, 2594.6, 2634.3,
            ],
            WAIST_0,
        ],
        waist_seam: None,
        traced_hem: Some((
            1,
            [
                611.4, 655.6, 705.0, 752.8, 799.8, 871.0, 911.2, 947.2, 983.2,
            ],
        )),
        opening: Some([
            211.0, 211.0, 210.0, 209.0, 209.0, 208.0, 207.0, 208.0, 208.0,
        ]),
        open_centre: false,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Feet,
            counts: &[read(Place::Waist, HIPS, WAIST_0)],
        },
        worn: Answer {
            verdict: Verdict::Yes,
            way: Way::Feet,
            counts: &[reckoned(Place::Hips, HIPS, HIP_RUOTA)],
        },
        doubt: "Which way to name: over the head works as well (waist open, hips wider than the bust). By the feet, as one puts on a skirt.",
    },
    // The waist is 254 mm short of the hips; the legs let the foot through as they are.
    Garment {
        name: "pantaloni",
        rings: &[LEG, LEG, WAIST_HELD],
        waist_seam: None,
        traced_hem: None,
        opening: Some([
            229.0, 231.0, 232.0, 231.0, 230.0, 229.0, 228.0, 226.0, 224.0,
        ]),
        open_centre: false,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Feet,
            counts: &[
                read(Place::Waist, HIPS, WAIST_HELD),
                read(Place::Leg, FOOT, LEG),
            ],
        },
        worn: Answer {
            verdict: Verdict::Yes,
            way: Way::Feet,
            counts: &[
                reckoned(Place::Hips, HIPS, HIP_10),
                read(Place::Leg, FOOT, LEG),
            ],
        },
        doubt: "",
    },
    // `pantaloni` with a fly of 160 mm and a waistband, which opens with it (D209). The opening of
    // `pantaloni` goes down to the hips, 224 to 232 mm; the fly stops before, where the trousers
    // are 3 to 6 mm short of the hips: at every size they go on, and just.
    Garment {
        name: "pantaloni-patta",
        rings: &[LEG, LEG, WAIST_HELD],
        waist_seam: None,
        traced_hem: None,
        opening: Some([160.0; 9]),
        open_centre: false,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Feet,
            counts: &[
                read(Place::Waist, HIPS, WAIST_HELD),
                read(Place::Leg, FOOT, LEG),
            ],
        },
        worn: Answer {
            verdict: Verdict::Just,
            way: Way::Feet,
            counts: &[
                read(Place::Waist, HIPS, FLY),
                read(Place::Hips, HIPS, FLY),
                read(Place::Leg, FOOT, LEG),
            ],
        },
        doubt: "Which place to name: the section is between the waist and the hips, and has the name of the nearer. At 38 and 40, above the stop, the trousers narrow as fast as the fly opens them, and the least is nearer the waist; at the others it is nearer the hips.",
    },
    // The legs are joined: only by the feet, and the hips pass the neckline first.
    Garment {
        name: "tuta",
        rings: &[NECK_10, ARM_10, ARM_10, LEG, LEG],
        waist_seam: Some((4, WAIST_10)),
        traced_hem: None,
        opening: Some([
            560.0, 562.0, 565.0, 565.0, 566.0, 567.0, 567.0, 566.0, 565.0,
        ]),
        open_centre: false,
        shut: Answer {
            verdict: Verdict::No,
            way: Way::Feet,
            counts: &[
                read(Place::Neckline, HIPS, NECK_10),
                read(Place::Waist, HIPS, WAIST_10),
                read(Place::Leg, FOOT, LEG),
            ],
        },
        worn: Answer {
            verdict: Verdict::Yes,
            way: Way::Feet,
            counts: &[
                reckoned(Place::Hips, HIPS, HIP_10),
                read(Place::Leg, FOOT, LEG),
            ],
        },
        doubt: "The arms go in after the hips, through the open back; no place asks for the shoulders.",
    },
];

/// The length along line `curve` of the seams between two pieces, as sewn, over the body.
fn seam_mm(engine: &Engine, curve: u32, times: f64) -> f64 {
    let seams = &engine.scene().pattern.seams().seams;
    let on_it = seams
        .iter()
        .filter(|s| s.curve == curve && s.kind == SeamKind::Join && !s.sides[1].twin);
    times * on_it.map(|s| s.len_mm[0] / s.fullness[0]).sum::<f64>()
}

/// The length along line `curve` of the outlines as traced, over the body.
fn traced_mm(engine: &Engine, pieces: &Pieces, curve: u32, times: f64) -> f64 {
    let outlines = pieces
        .ids
        .iter()
        .filter_map(|&id| engine.scene().pattern.outline(id));
    let edges = outlines.flat_map(|o| &o.edges).filter(|e| e.curve == curve);
    times * edges.map(|e| e.len_mm).sum::<f64>()
}

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

fn close(what: &str, found: f64, table: f64, tol: f64) {
    assert!(
        (found - table).abs() <= tol,
        "{what}: {found:.2} mm, the table says {table}"
    );
}

#[test]
fn the_numbers_the_verdicts_start_from() {
    let mut found = Rings::new();
    let mut ws = PassageWorkspace::default();
    for g in &GARMENTS {
        let path = golden_dir().join(g.name).join("project.json");
        let json = std::fs::read_to_string(&path).expect("a garment");
        for (k, size) in SIZES.into_iter().enumerate() {
            let what = format!("{} {size}", g.name);
            let engine = garment(&json, size);
            let (pattern, body) = (&engine.scene().pattern, &engine.scene().body);
            let pieces = Pieces::of(&engine);
            let sewn = pieces.sewn(&engine);
            let list: Vec<RingPiece<'_>> = sewn
                .iter()
                .map(|piece| RingPiece {
                    outline: piece.outline,
                    centre: piece.centre,
                    gather: piece.gather,
                    copy: piece.copy,
                })
                .collect();
            rings(pattern.seams(), &list, &mut found);
            assert_eq!(found.missing, 0, "{what}");
            assert_eq!(found.rings.len(), g.rings.len(), "{what}: rings");
            for (i, (ring, table)) in found.rings.iter().zip(g.rings).enumerate() {
                assert!(ring.closed, "{what}: ring {i}");
                close(
                    &format!("{what}: ring {i}"),
                    ring.sewn_mm,
                    table[k],
                    LEN_TOL_MM,
                );
            }
            let open = found.edges.iter().any(|e| e.next == Crossing::Open);
            assert_eq!(open, g.open_centre, "{what}: a centre left open");

            // Traced on one side only, but for the garment that is not the same on both.
            let times = if g.name == "abito-monospalla" {
                1.0
            } else {
                2.0
            };
            if let Some((curve, table)) = g.waist_seam {
                let mm = seam_mm(&engine, curve, times);
                close(&format!("{what}: waist seam"), mm, table[k], LEN_TOL_MM);
            }
            if let Some((curve, table)) = g.traced_hem {
                let mm = traced_mm(&engine, &pieces, curve, times);
                close(&format!("{what}: traced hem"), mm, table[k], LEN_TOL_MM);
            }
            let opening = pattern.openings().first();
            assert_eq!(opening.is_some(), g.opening.is_some(), "{what}: opening");
            if let Some((o, table)) = opening.zip(g.opening) {
                assert_eq!(o.back, g.name != "pantaloni-patta", "{what}: at the back");
                close(
                    &format!("{what}: opening"),
                    o.total_mm,
                    table[k],
                    OPENING_TOL_MM,
                );
            }

            let girths = passage_girths(body.asset(), body.skin_positions(), &mut ws);
            for (girth, table) in [
                (girths.head, HEAD),
                (girths.hand, HAND),
                (girths.foot, FOOT),
                (girths.bust, BUST),
                (girths.shoulders, SHOULDERS),
                (girths.hips, HIPS),
            ] {
                close(
                    &format!("{what}: body"),
                    girth.needed_mm(),
                    table[k],
                    LEN_TOL_MM,
                );
            }
        }
    }
}

/// The verdicts are what the rule makes of the numbers beside them. Printed with
/// `--nocapture`.
#[test]
fn the_verdicts_follow_from_the_counts() {
    println!("| Garment | Size | | Verdict | Way | Tightest | Need | Have | Room |");
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for g in &GARMENTS {
        for (state, answer) in [("shut", g.shut), ("worn", g.worn)] {
            for (k, size) in SIZES.into_iter().enumerate() {
                let what = format!("{} {size} {state}", g.name);
                let room = |c: &Count| c.have[k] - c.need[k];
                let tightest = answer
                    .counts
                    .iter()
                    .min_by(|a, b| room(a).total_cmp(&room(b)));
                let Some(c) = tightest else {
                    assert_eq!(answer.verdict, Verdict::Yes);
                    assert!(matches!(answer.way, Way::Undone | Way::UndoneFront));
                    println!("| {} | {size} | {state} | Yes | Undone | | | | |", g.name);
                    continue;
                };
                let mm = room(c);
                let verdict = if mm < NO_MM {
                    Verdict::No
                } else if mm <= JUST_MM {
                    Verdict::Just
                } else {
                    Verdict::Yes
                };
                assert_eq!(verdict, answer.verdict, "{what}: {mm:.1} mm at {:?}", c.at);
                if answer.way == Way::Head && verdict != Verdict::No {
                    let trunk = |c: &&Count| matches!(c.at, Place::Waist | Place::Hips);
                    for c in answer.counts.iter().filter(trunk) {
                        let mm = c.have[k] - SHOULDERS[k];
                        assert!(mm > JUST_MM, "{what}: {mm:.1} mm over the shoulders");
                    }
                }
                // A reckoned girth decides nothing unless it is far from the limits.
                assert!(
                    !c.reckoned || mm > 2.0 * JUST_MM,
                    "{what}: {mm:.1} mm reckoned"
                );
                println!(
                    "| {} | {size} | {state} | {verdict:?} | {:?} | {:?} | {:.0} | {:.0} | {mm:+.0} |",
                    g.name, answer.way, c.at, c.need[k], c.have[k]
                );
            }
        }
        // Shut, only those pulled on by an elastic can be put on; for the others an opening is what
        // makes the difference.
        if g.name.ends_with("-elastico") {
            assert_eq!(g.shut.verdict, Verdict::Yes, "{}", g.name);
            continue;
        }
        assert_eq!(g.shut.verdict, Verdict::No, "{}", g.name);
        let opens = g.open_centre || g.opening.is_some();
        assert_eq!(g.worn.verdict != Verdict::No, opens, "{}", g.name);
        if !g.doubt.is_empty() {
            println!("{}: {}", g.name, g.doubt);
        }
    }
}

#[test]
fn every_reference_garment_is_in_the_table_or_is_half_a_garment() {
    let found: BTreeSet<String> = std::fs::read_dir(golden_dir())
        .expect("the reference garments")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.join("project.json").is_file())
        .filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
        .collect();
    let table = GARMENTS.iter().map(|g| g.name).chain(HALVES);
    assert_eq!(found, table.map(str::to_owned).collect());
    for name in HALVES {
        let path = golden_dir().join(name).join("project.json");
        let json = std::fs::read_to_string(path).expect("a garment");
        assert!(
            !json.contains("\"symmetry\": true"),
            "{name}: the mirror is off"
        );
    }
}

/// A section is level and a waist is not: the girths of the two differ by this much, mm.
const SECTION_TOL_MM: f64 = 8.0;
/// A girth reckoned by hand is this near, mm.
const RECKONED_TOL_MM: f64 = 30.0;
/// Two places whose rooms differ by less than this can be named one for the other, mm.
const TIE_MM: f64 = 12.0;

fn same_place(table: Place, found: entry::Place) -> bool {
    matches!(
        (table, found),
        (Place::Neckline, entry::Place::Neckline)
            | (Place::Waist, entry::Place::Waist)
            | (Place::Hips, entry::Place::Hips)
            | (Place::Leg, entry::Place::Leg)
            | (Place::Sleeve, entry::Place::Sleeve)
    )
}

#[test]
fn the_check_says_what_the_table_says() {
    let (mut wrong, mut answers) = (Vec::new(), 0);
    for g in &GARMENTS {
        let path = golden_dir().join(g.name).join("project.json");
        let json = std::fs::read_to_string(&path).expect("a garment");
        for (k, size) in SIZES.into_iter().enumerate() {
            let engine = garment(&json, size);
            let read = EntryGarment::of(&engine);
            let shut = (g.shut, read.check(&EntryOpenings::default()));
            let worn = (g.worn, read.check(&read.worn(&engine)));
            for (state, (table, found)) in [("shut", shut), ("worn", worn)] {
                answers += 1;
                let verdict = match table.verdict {
                    Verdict::Yes => entry::Verdict::Yes,
                    Verdict::Just => entry::Verdict::Just,
                    Verdict::No => entry::Verdict::No,
                };
                let way = match table.way {
                    Way::Feet => entry::Way::Feet,
                    Way::Head => entry::Way::Head,
                    Way::Undone => entry::Way::Undone(OpenSide::Back),
                    Way::UndoneFront => entry::Way::Undone(OpenSide::Front),
                };
                let mut right = found.verdict == verdict && found.way == Some(way);
                let room = |c: &Count| c.have[k] - c.need[k];
                let least = table.counts.iter().map(room).reduce(f64::min);
                right &= match (least, found.at) {
                    (None, None) => true,
                    (Some(least), Some(at)) => table.counts.iter().any(|c| {
                        let tol = if c.reckoned {
                            RECKONED_TOL_MM
                        } else {
                            SECTION_TOL_MM
                        };
                        same_place(c.at, at)
                            && room(c) - least < TIE_MM
                            && (found.need_mm - c.need[k]).abs() < LEN_TOL_MM
                            && (found.have_mm - c.have[k]).abs() < tol
                    }),
                    _ => false,
                };
                if !right {
                    wrong.push(format!("{} {size} {state}: {found:?}", g.name));
                }
                let one = g.name == "abito-monospalla";
                assert_eq!(found.one_shoulder, one, "{} {size}", g.name);
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {answers}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    for name in HALVES {
        let path = golden_dir().join(name).join("project.json");
        let json = std::fs::read_to_string(path).expect("a garment");
        for size in SIZES {
            let engine = garment(&json, size);
            let read = EntryGarment::of(&engine);
            let found = read.check(&read.worn(&engine));
            assert_eq!(found.silence, Some(Silence::Shape), "{name} {size}");
            assert_eq!(found.verdict, entry::Verdict::Unknown, "{name} {size}");
        }
    }
}

/// The girth of a fan at the hips, as reckoned from what the hem gained, against the pattern:
/// at the height of the hips on the two sides of each panel, the chord between them and, from
/// the angle the sides make, the arc.
#[test]
fn a_fan_is_as_wide_as_the_pattern() {
    let path = golden_dir().join("gonna-ruota").join("project.json");
    let json = std::fs::read_to_string(&path).expect("a garment");
    for size in SIZES {
        let engine = garment(&json, size);
        let read = EntryGarment::of(&engine);
        let found = read.check(&read.worn(&engine));
        assert_eq!(found.at, Some(entry::Place::Hips), "{size}");
        let hips = engine
            .scene()
            .body
            .ref_line(mou_core::RefLineKey::Hips)
            .points;
        #[allow(clippy::cast_precision_loss)]
        let hip_y = hips.iter().map(|p| f64::from(p.y)).sum::<f64>() / hips.len() as f64;
        let mut arcs = 0.0;
        for part in &read.parts {
            let count = part.opened.edges.len();
            let gained = |e: &usize| part.opened.edges[*e].len_mm - part.hemmed.edges[*e].len_mm;
            let hem = (0..count)
                .max_by(|a, b| gained(a).total_cmp(&gained(b)))
                .expect("edges");
            // The two sides, each from the hem up; the point and the direction at the hips.
            let sides = [
                ((hem + count - 1) % count, true),
                ((hem + 1) % count, false),
            ]
            .map(|(e, down)| {
                let rim: Vec<u32> = part.mesh.arc_vertices(e).collect();
                let low = if down { rim[rim.len() - 1] } else { rim[0] };
                let left = part.opened.edges[e].len_mm - part.outline.edges[e].len_mm;
                let up = left - (part.pos[low as usize].y - hip_y);
                let mut line = part.opened.edge_points(e).to_vec();
                if down {
                    line.reverse();
                }
                let mut walked = 0.0;
                line.windows(2)
                    .find_map(|w| {
                        let len = w[0].distance(w[1]);
                        walked += len;
                        (walked >= up).then(|| {
                            let dir = (w[1] - w[0]) / len;
                            (w[1] - dir * (walked - up), dir)
                        })
                    })
                    .expect("the hips on the side")
            });
            let [(p, a), (q, b)] = sides;
            let half = 0.5 * a.angle_to(b).abs();
            arcs += 2.0 * p.distance(q) * half / half.sin();
        }
        println!(
            "{size}: reckoned {:.0}, on the pattern {arcs:.0}",
            found.have_mm
        );
        assert!((found.have_mm - arcs).abs() < 0.01 * arcs, "{size}");
    }
}

/// The girth of the convex hull of the body at height `y`, without the arms, mm.
fn hull_mm(engine: &Engine, y: f64) -> f64 {
    /// The hands are farther than this from the middle, the hips nearer.
    const ARMS_MM: f32 = 260.0;
    let body = &engine.scene().body;
    let skin = body.skin_positions();
    let mut points: Vec<DVec2> = Vec::new();
    for t in body.asset().topology.triangles() {
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            let (p, q) = (skin[t[i] as usize], skin[t[j] as usize]);
            let (above, below) = (f64::from(p.y) - y, f64::from(q.y) - y);
            if above * below < 0.0 && p.x.abs().max(q.x.abs()) < ARMS_MM {
                let at = p.as_dvec3().lerp(q.as_dvec3(), above / (above - below));
                points.push(DVec2::new(at.x, at.z));
            }
        }
    }
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |points: &mut dyn Iterator<Item = DVec2>| {
        let mut hull: Vec<DVec2> = Vec::new();
        for p in points {
            while let [.., a, b] = hull[..]
                && (b - a).perp_dot(p - a) <= 0.0
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>()
    };
    half(&mut points.iter().copied()) + half(&mut points.iter().rev().copied())
}

/// [`FLY`] by another road: at the stop of the fly, 160 mm down the slanting centre from the
/// waist and so 157 lower, the trousers are the hull of the body and 10 mm all round. The section
/// of the pattern follows the hollows of the back too, and is not level where the piece is not.
#[test]
fn the_fly_ends_where_the_hips_just_pass() {
    const TOL_MM: f64 = 20.0;
    let path = golden_dir().join("pantaloni-patta").join("project.json");
    let json = std::fs::read_to_string(&path).expect("a garment");
    for (size, table) in SIZES.into_iter().zip(FLY) {
        let engine = garment(&json, size);
        let waist = engine
            .scene()
            .body
            .ref_line(mou_core::RefLineKey::Waist)
            .points;
        let front = waist.iter().filter(|p| p.x.abs() < 15.0);
        let front = front.max_by(|a, b| a.z.total_cmp(&b.z)).expect("a waist");
        let mm = hull_mm(&engine, f64::from(front.y) - 157.0) + std::f64::consts::TAU * 10.0;
        println!("{size}: {mm:.0} round the body, {table} on the pattern");
        close(&format!("{size}"), mm, table, TOL_MM);
    }
}
