# What a tap takes away: what the walks still find

`crates/mou-core/tests/walk.rs`, on 31 December. Each finding is its shortest sequence, which replays by itself with
`walk_found.rs`'s `after(name, &[..])`, and the block of seeds it came from (`MOU_WALK_SEED`).

A tap says what goes, no more and no less: where the piece has to be laid again to know, a second table lays it, a
slice at each frame (`engine/losses.rs`; `scene/tap_losses` in the benches). The walk has no tolerance for it any
more.

Not of the losses, found by the same walks and closed on the 31st (each is in `walk_found.rs`):

- A sleeve cut at the elbow lost the end whose wrist strays onto the hand: 21 cm² of hand were 3 % of the
  sleeve and 8 % of its end, over the 5 % a piece may have. The part is 25 % now, the 25 cm² are the same; and
  what is cut off a piece is a piece also where it cannot be worn, and says so.
- A zip in the place of an elastic is looked at once the garment is computed without it: it becomes the one the
  check asks for, in the step of the tap, or the tap is taken back and the chip says why.
- A small piece lost its area at another size, its seed 1.5 mm beyond a line: the print had a hole. The seed goes
  back into the area the piece had in the cut before, in the step of the size, in the document. An area that was of
  no piece is given to none: that of a piece taken away stays away, and the walk looks for it (`back`). Until such a
  size is worn the check of the sizes counts a piece less there, and keeps it apart from the others.
- "Not known" after an opening is gone: the check offers the zip with which the wearer surely gets in, and the
  table says it. The cover of the PDF still says nothing where it is not known.
- Two drags left open: the walk forgot one of the two pointers. A hem beside a piece taken away: the walk
  measured what goes round nobody; a line that borders no piece somewhere is skipped, no other. Both rules of the walk were wrong.

With no tolerance, 1200 walks (blocks 1301000 to 1304000, 300 each) had no tap that says too little or too much.

## The second round of the 31st

Blocks 1510000 to 1530000 (2000 walks each) and 1610000 to 1630000 (1500 each), each one cured in `walk_found.rs`:

- The order of the sewing left a line half sewn where another crosses it: in a ring of lines, and where a seam waits
  for the buttons. Such an order is taken only where there is no other.
- A zip was offered as 3 cm in a seam where only 3.5 hold.
- A jersey garment whose way in is not known is offered the zip that is surely enough, as the others are.
- An elastic did not say the pocket, nor a collar the buttons, that go once the pieces are opened or laid anew.

Left: `corpetto-manica`, `Size(46), Node(4, 16.0, -15.0, false), Tap("cuff", 2, 11)`. The node leaves a gap of 5 mm
between the sleeve and the armhole; with the cuff the check no longer reads the shape and is silent. The back still
opens.

Left too: at another size a line may be on the other side of the one it was drawn along, and what it cuts there is
of no piece (`corpetto-manica-lunga`, `Stroke(true, [416.0, 228.0], [359.0, 400.0]), Size(38)`: a hole of 85 cm²).
A piece that fills it was tried and taken back: at the first size it stays as a sliver of 3 cm², and taking pieces
away in the step of a size lost the margins of one that comes back. The two tests are in `walk_found.rs`, ignored.
A size takes no piece away and changes no setting: the walk looks at every one, there and back.

600 walks after that (blocks 1810000 to 1830000) found the same kind in `tuta`, `Size(54), Stroke(false, [436.0, 339.0],
[290.0, 493.0]), Size(52)`; open.
The new rule found four garments where a seed went into a gap beside its piece at another size, and stayed there
at the first: the piece was left with a sliver. An area with less than a
tenth of the cloth of the piece takes no seed any more.
