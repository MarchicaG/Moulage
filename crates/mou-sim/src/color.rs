//! Colours of the constraints for the parallel solver (M4-T06; D64, D66).
//!
//! A pass of the solver runs the constraints of one colour at once, each writing the
//! vertices it touches (Gauss–Seidel between colours, no race inside one). That needs a
//! partition in which **no vertex is in two constraints of the same colour**: a colouring of
//! the graph whose nodes are the constraints, two of them joined when they share a vertex.
//! Triangles (three vertices) and links (two) are coloured the same way, each on its own.
//!
//! # Method
//!
//! Greedy first fit, in the order the constraints are given: a constraint takes the lowest
//! colour none of its vertices has yet. A bit per colour and per vertex (`u64`: at most
//! [`MAX_COLORS`]) makes "the lowest free colour" one `trailing_zeros`. First fit never uses
//! more than one colour above the largest number of constraints that conflict with one
//! (Welsh and Powell 1967, "An upper bound for the chromatic number of a graph", which also
//! orders the nodes by degree; here the order is the one given, so that the result is
//! readable off the mesh). A vertex in `d` constraints needs `d` colours whatever the
//! method: 6 on a lattice cut the same way everywhere, 8 on a chequerboard. First fit gives
//! 6 or 7 and 8 there when the triangles come in rows, and up to four more on the band
//! between the lattice and the border of a piece: 9 to 11 and 11 to 12 on the reference
//! garments, the last two or three colours holding a few triangles each
//! (`tests/color.rs`, `mou-core/tests/sim_pack_golden.rs`).
//!
//! # Fewer colours: rounds of iterated greedy
//!
//! A colour is a compute pass in every substep, however few constraints it holds. A
//! **round** (Culberson 1992, "Iterated greedy graph coloring and the difficulty
//! landscape") is first fit again with the constraints taken colour by colour, the last
//! colour first: the constraints of an old colour share no vertex, so they all fit in one
//! new colour, and the new colouring never has more colours than the old one. The few
//! constraints of the tail, coloured first, find room in the low colours. Two rounds take
//! the reference garments from 11–12 colours to 10 (chequerboard) and from 9–11 to 8–9
//! (squares cut the same way); more rounds gain next to nothing ([`ROUNDS_COMPACT`]).
//! A round costs one more sweep over the constraints.
//!
//! # The order, which the solver feels
//!
//! The colours are solved one after the other and the last one solved has the last word, so
//! the order is part of the result (M4-T05: the hanging strip stretches by 2.5% or 4.0% at
//! 15 substeps depending on how the squares are cut, which changes both the colours and
//! their order). What is fixed here:
//!
//! - **Colour `c` is the `c`-th lowest free colour of first fit**, so colour 0 holds the
//!   first constraint and every constraint that found nothing in its way, and the sizes
//!   mostly decrease: the last colours are the few constraints of the band at the border.
//!   With no rounds ([`ROUNDS_NONE`]) that is first fit in the order given, the colouring
//!   the reference solver was measured with (`cpu::greedy_colors`). After rounds it is
//!   first fit in the order of the last round: still decreasing sizes, still the same on
//!   every run, but a different partition, so a different answer of the solver within
//!   its tolerance.
//! - **Inside a colour the constraints are in the order given** (it does not change the
//!   result, they share nothing; it keeps the memory walked in order).
//! - [`ColorOrder::Ascending`] solves colour 0 first; [`ColorOrder::Descending`] solves it
//!   last, with the same partition. Alternating the two from one substep to the next needs
//!   no second colouring: [`reverse_groups`] gives the other view of the same one, and on
//!   the GPU a colour is a range of a dispatch, so the ranges are simply walked backwards.
//!
//! # Twins
//!
//! The last word is also what made a garment that starts as its own mirror image come to rest
//! lopsided. A piece cut twice is two meshes without a common vertex, and first fit gives the
//! second the colours of the first. A piece on the fold is one mesh: its second half was
//! coloured after the first and round it, so a quarter of the triangles of `gonna-ruota` were
//! solved in another order than their images. After one step the two sides were 0.3 to 0.5 mm
//! apart; a wide skirt, which may fall into its folds in more than one way, made of that up to
//! 119 mm at rest (`mou-core/tests/wheel_twins.rs`).
//!
//! [`Coloring::color_twinned`] colours a constraint and its image together, with the lowest colour
//! free for both. Those on the fold share a vertex with their image and cannot have its colour: one
//! goes first, and it is the image every other time, so that along the fold neither side always has
//! the last word. A pair has the neighbours of both in its way, so a colouring may take a few
//! colours more (a sheet on the fold cut like a chessboard: 8 become 8 to 11).
//!
//! Which one the garment is solved with is for the probe of M4-T07 to say.
//!
//! Nothing here allocates once a [`Coloring`] has held as many constraints and vertices.

/// The most colours a colouring may use: one bit each in a `u64` per vertex. A lattice needs
/// 8 and a garment about a dozen; past this the mesh is not one a piece gives.
pub const MAX_COLORS: usize = u64::BITS as usize;

/// What [`Coloring::color_twinned`] takes for a constraint without a mirror image.
pub const NO_TWIN: u32 = u32::MAX;

/// Not coloured yet: over every colour.
const UNCOLORED: u8 = u8::MAX;

/// Constraint `k` as the tables name it.
#[allow(clippy::cast_possible_truncation)] // counted in u32 by `first_fit`
fn index(k: usize) -> u32 {
    k as u32
}

/// No round of iterated greedy: first fit in the order given.
pub const ROUNDS_NONE: u32 = 0;

/// The rounds of iterated greedy after which the reference garments stop losing colours
/// (measured: 12 → 10 colours at most; four and eight rounds give the same counts).
pub const ROUNDS_COMPACT: u32 = 2;

/// Why a set of constraints cannot be coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorError {
    /// The vertices are not a whole number of constraints.
    Length,
    /// A constraint names a vertex past the end.
    Index { constraint: u32 },
    /// A constraint names the same vertex twice: it would share a vertex with itself.
    Repeated { constraint: u32 },
    /// More than [`MAX_COLORS`] colours: a vertex in dozens of constraints.
    TooManyColors { constraint: u32 },
    /// More than `u32::MAX` constraints or vertices.
    TooLarge,
}

impl std::fmt::Display for ColorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Length => write!(f, "the vertices are not a whole number of constraints"),
            Self::Index { constraint } => {
                write!(f, "constraint {constraint} names a vertex past the end")
            }
            Self::Repeated { constraint } => {
                write!(f, "constraint {constraint} names a vertex twice")
            }
            Self::TooManyColors { constraint } => {
                write!(
                    f,
                    "constraint {constraint} needs more than {MAX_COLORS} colours"
                )
            }
            Self::TooLarge => write!(f, "more constraints or vertices than a u32 counts"),
        }
    }
}

impl std::error::Error for ColorError {}

/// The order the colours are solved in. See the [module docs](self).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorOrder {
    /// Colour 0 of first fit first: the large colours, then the few of the border.
    #[default]
    Ascending,
    /// The same partition, colour 0 last.
    Descending,
}

/// A colouring, and the buffers it is made in. Reused from one call to the next.
#[derive(Clone, Debug, Default)]
pub struct Coloring {
    /// Per vertex, a bit per colour one of its constraints has.
    used: Vec<u64>,
    /// Per constraint, its colour of first fit.
    color_of: Vec<u8>,
    /// The constraints grouped by colour, in the order given inside a colour.
    order: Vec<u32>,
    /// Colour `c` is `order[offsets[c]..offsets[c + 1]]`.
    offsets: Vec<u32>,
    /// Where the next constraint of each colour goes.
    cursor: Vec<u32>,
    /// The constraints in the order a round takes them.
    sequence: Vec<u32>,
}

impl Coloring {
    /// An empty colouring.
    pub fn new() -> Self {
        Self::default()
    }

    /// Colours constraints of `stride` vertices each, listed flat in `vertices`, over
    /// `vertex_count` vertices: first fit, then `rounds` rounds of iterated greedy
    /// ([`ROUNDS_NONE`], [`ROUNDS_COMPACT`]), the colours in the order `order`.
    ///
    /// The same input gives the same output, whatever the colouring held before.
    ///
    /// # Errors
    /// See [`ColorError`]; the colouring is then empty.
    ///
    /// # Panics
    /// If `stride` is 0.
    pub fn color(
        &mut self,
        vertex_count: usize,
        stride: usize,
        vertices: &[u32],
        order: ColorOrder,
        rounds: u32,
    ) -> Result<(), ColorError> {
        self.color_twinned(vertex_count, stride, vertices, &[], order, rounds)
    }

    /// [`Coloring::color`] of constraints that have mirror images among them: constraint
    /// `twins[k]` is the image of `k` and `k` of it, [`NO_TWIN`] has none; an empty table is no
    /// constraint with one. See the [module docs](self), "Twins".
    ///
    /// # Errors
    /// See [`ColorError`]; the colouring is then empty.
    ///
    /// # Panics
    /// If `stride` is 0.
    pub fn color_twinned(
        &mut self,
        vertex_count: usize,
        stride: usize,
        vertices: &[u32],
        twins: &[u32],
        order: ColorOrder,
        rounds: u32,
    ) -> Result<(), ColorError> {
        let mut done = self.first_fit(vertex_count, stride, vertices, twins);
        for _ in 0..rounds {
            if let Ok(colors) = done {
                done = Ok(self.round(stride, vertices, colors));
            }
        }
        match done {
            Ok(colors) => self.group(colors, order),
            Err(_) => self.clear(),
        }
        done.map(|_| ())
    }

    /// Empties the colouring, keeping its buffers.
    pub fn clear(&mut self) {
        self.color_of.clear();
        self.order.clear();
        self.offsets.clear();
        self.offsets.push(0);
    }

    /// The colour of every constraint by first fit, a constraint and its twin together;
    /// returns how many colours.
    fn first_fit(
        &mut self,
        vertex_count: usize,
        stride: usize,
        vertices: &[u32],
        twins: &[u32],
    ) -> Result<usize, ColorError> {
        assert!(stride > 0, "a constraint has vertices");
        if !vertices.len().is_multiple_of(stride) {
            return Err(ColorError::Length);
        }
        if u32::try_from(vertices.len()).is_err() || u32::try_from(vertex_count).is_err() {
            return Err(ColorError::TooLarge);
        }
        self.used.clear();
        self.used.resize(vertex_count, 0);
        for (k, constraint) in vertices.chunks_exact(stride).enumerate() {
            #[allow(clippy::cast_possible_truncation)] // counted in u32 above
            let at = k as u32;
            for (c, &v) in constraint.iter().enumerate() {
                if v as usize >= vertex_count {
                    return Err(ColorError::Index { constraint: at });
                }
                if constraint[..c].contains(&v) {
                    return Err(ColorError::Repeated { constraint: at });
                }
            }
        }
        let count = vertices.len() / stride;
        self.color_of.clear();
        self.color_of.resize(count, UNCOLORED);
        let of = |k: usize| &vertices[stride * k..stride * (k + 1)];
        let (mut colors, mut image_first) = (0, false);
        for k in 0..count {
            if self.color_of[k] != UNCOLORED {
                continue;
            }
            let twin = twins.get(k).map(|&t| t as usize);
            // Only a later constraint that says the same: a table that does not is no harm.
            let twin = twin.filter(|&t| t > k && t < count && twins.get(t) == Some(&index(k)));
            let Some(twin) = twin else {
                colors = colors.max(self.give(&[k], of)?);
                continue;
            };
            if of(k).iter().any(|v| of(twin).contains(v)) {
                let [first, then] = if image_first { [twin, k] } else { [k, twin] };
                image_first = !image_first;
                colors = colors.max(self.give(&[first], of)?);
                colors = colors.max(self.give(&[then], of)?);
            } else {
                colors = colors.max(self.give(&[k, twin], of)?);
            }
        }
        Ok(colors)
    }

    /// Gives the constraints of `group`, which share no vertex, the lowest colour free for all of
    /// them; returns how many colours that takes. `of` has the vertices of a constraint.
    fn give<'a>(
        &mut self,
        group: &[usize],
        of: impl Fn(usize) -> &'a [u32],
    ) -> Result<usize, ColorError> {
        let vertices = || group.iter().flat_map(|&k| of(k));
        let taken = vertices().fold(0_u64, |m, &v| m | self.used[v as usize]);
        let color = (!taken).trailing_zeros();
        if color as usize >= MAX_COLORS {
            return Err(ColorError::TooManyColors {
                constraint: index(group[0]),
            });
        }
        for &v in vertices() {
            self.used[v as usize] |= 1 << color;
        }
        for &k in group {
            #[allow(clippy::cast_possible_truncation)] // under MAX_COLORS
            {
                self.color_of[k] = color as u8;
            }
        }
        Ok(color as usize + 1)
    }

    /// One round of iterated greedy on a colouring of `colors` colours: first fit with the
    /// constraints taken colour by colour, the last colour first, in the order given inside
    /// a colour. Returns how many colours, never more than before: the constraints of old
    /// colour `c` share no vertex, so by induction they all fit under new colour
    /// `colors − c`.
    fn round(&mut self, stride: usize, vertices: &[u32], colors: usize) -> usize {
        self.group(colors, ColorOrder::Descending);
        std::mem::swap(&mut self.order, &mut self.sequence);
        self.used.fill(0);
        let mut colors = 0;
        for &k in &self.sequence {
            let constraint = &vertices[stride * k as usize..stride * (k as usize + 1)];
            let taken = constraint
                .iter()
                .fold(0_u64, |m, &v| m | self.used[v as usize]);
            let color = (!taken).trailing_zeros();
            debug_assert!((color as usize) < MAX_COLORS, "a round adds no colour");
            for &v in constraint {
                self.used[v as usize] |= 1 << color;
            }
            colors = colors.max(color as usize + 1);
            #[allow(clippy::cast_possible_truncation)] // under MAX_COLORS
            {
                self.color_of[k as usize] = color as u8;
            }
        }
        colors
    }

    /// Groups the constraints by colour (a counting sort: stable, so the order given is
    /// kept inside a colour), the colours in the order `order`.
    fn group(&mut self, colors: usize, order: ColorOrder) {
        // The place of first-fit colour `c` among the groups.
        let place = |c: u8| match order {
            ColorOrder::Ascending => usize::from(c),
            ColorOrder::Descending => colors - 1 - usize::from(c),
        };
        self.offsets.clear();
        self.offsets.resize(colors + 1, 0);
        for &c in &self.color_of {
            self.offsets[place(c) + 1] += 1;
        }
        for c in 0..colors {
            self.offsets[c + 1] += self.offsets[c];
        }
        self.cursor.clear();
        self.cursor.extend_from_slice(&self.offsets[..colors]);
        self.order.clear();
        self.order.resize(self.color_of.len(), 0);
        for (k, &c) in self.color_of.iter().enumerate() {
            let slot = &mut self.cursor[place(c)];
            #[allow(clippy::cast_possible_truncation)] // counted in u32 by `first_fit`
            {
                self.order[*slot as usize] = k as u32;
            }
            *slot += 1;
        }
    }

    /// How many colours.
    pub fn colors(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    /// The constraints grouped by colour: indices into the constraints given.
    pub fn order(&self) -> &[u32] {
        &self.order
    }

    /// Colour `c` is `order()[offsets()[c]..offsets()[c + 1]]`: one more than the colours.
    pub fn offsets(&self) -> &[u32] {
        &self.offsets
    }

    /// The constraints of colour `c`, in the order given; empty past the last colour.
    pub fn color_group(&self, c: usize) -> &[u32] {
        match (self.offsets.get(c), self.offsets.get(c + 1)) {
            (Some(&from), Some(&to)) => &self.order[from as usize..to as usize],
            _ => &[],
        }
    }
}

/// The same groups in the opposite order: group `c` of the output is group `n − 1 − c` of
/// the input, its content untouched. Twice is the identity. For solving the colours one
/// way in a substep and the other way in the next (see the [module docs](self)).
///
/// `order` and `offsets` are grouped as [`Coloring::order`] and [`Coloring::offsets`];
/// offsets that are not increasing ranges of `order` give an empty output.
///
/// Does not allocate once the outputs have the capacity.
pub fn reverse_groups(
    order: &[u32],
    offsets: &[u32],
    order_out: &mut Vec<u32>,
    offsets_out: &mut Vec<u32>,
) {
    order_out.clear();
    offsets_out.clear();
    offsets_out.push(0);
    let ranges = offsets.first() == Some(&0)
        && offsets.last().map(|&e| e as usize) == Some(order.len())
        && offsets.windows(2).all(|w| w[0] <= w[1]);
    if !ranges {
        return;
    }
    let mut end = 0;
    for range in offsets.windows(2).rev() {
        order_out.extend_from_slice(&order[range[0] as usize..range[1] as usize]);
        end += range[1] - range[0];
        offsets_out.push(end);
    }
}
