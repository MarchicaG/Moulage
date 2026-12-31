import { facingFoldLabel, type ExtraPath } from './bandLogic';
import { beside, MIN_TEXT_PX, namePlace, nameSize } from './patternLogic';
import { strings } from '../strings';

/** How what is written on a piece is turned in its frame: across it, and along its height (degrees). */
interface Turn {
  flat: string;
  along: number;
}

function turnOf(turned: boolean, lying: boolean): Turn {
  const flat = (turned ? -90 : 0) + (lying ? 90 : 0);
  return { flat: flat === 0 ? '' : ` rotate(${flat})`, along: lying && !turned ? 90 : -90 };
}

/**
 * A facing on the table (M8): a curved strip in the frame of its piece of the garment, so its name lies flat
 * where the strip is widest and its letter beside the edge sewn; where the two would be one over the other,
 * they are written in a line. One cut on the fold has it marked as the pieces of the garment. A tap on it is a
 * tap on that edge. The bag of a pocket, the stand and the collar are drawn so too.
 */
function FacingPiece({ piece, scale, frame, turn }: { piece: ExtraPath; scale: number; frame: object; turn: Turn }) {
  // A ring is as wide as its box only half way up: the name goes under the hole.
  const roomMm = piece.kind === 'flounce' ? 0.75 * piece.sizeMm[0] : piece.sizeMm[0];
  const fits = (text: string) => nameSize(text.length, roomMm, scale);
  // What to cut is written on the print: here the border and the part, or only the word on a small piece.
  const short = piece.name.split(/[,:]/)[0] ?? '';
  const name = fits(short) !== null ? short : strings.table.extraWord[piece.kind];
  const size = fits(name);
  const shape = { outlineD: piece.outlineD, nameAt: piece.centre, centre: piece.centre, sizeMm: piece.sizeMm, turned: piece.turned };
  const at = size === null ? piece.centre : namePlace(shape, (size * 0.56 * name.length + 12) / scale, size / scale);
  const foldAt = facingFoldLabel(piece, scale);
  const letterAt = beside(piece.outlineD, piece.letterAt, 12 / scale);
  // A tall narrow one (the facing of a front) with no room across takes its name along it, as a waistband.
  const tall = size === null && piece.sizeMm[1] > 2 * piece.sizeMm[0] && piece.sizeMm[0] * scale >= MIN_TEXT_PX + 6;
  const alongName = nameSize(short.length, piece.sizeMm[1], scale) !== null ? short : strings.table.extraWord[piece.kind];
  const alongSize = tall ? nameSize(alongName.length, piece.sizeMm[1], scale) : null;
  // On a curved strip the letter may be on the line of the name: then the letter alone, as when they are crowded.
  const struck =
    alongSize !== null && piece.kind !== 'flyFacing' && Math.abs(letterAt[0] - piece.centre[0]) * scale < (alongSize + 9) / 2 && Math.abs(letterAt[1] - piece.centre[1]) * scale < (alongSize * 0.56 * alongName.length + 13) / 2;
  const along = struck ? null : alongSize;
  // The facing of a fly is too narrow for its letter beside the name.
  const inLine = along !== null && piece.kind === 'flyFacing' && piece.sizeMm[0] * scale < 40;
  // The name is written from its baseline up: its middle is a third of its size above it.
  const joined = size !== null && Math.abs(letterAt[1] - (at[1] - size / 3 / scale)) * scale < (size + 13) / 2 && Math.abs(letterAt[0] - at[0]) * scale < size * 0.3 * name.length + 10;
  // In a line they may be wider than the piece: then the letter alone, the name would run into the next one.
  const crowded = joined && size * 0.56 * (name.length + 4) > piece.sizeMm[0] * scale;
  return (
    <g {...frame}>
      {piece.cutD !== '' && <path className="pt-cutband" d={`${piece.cutD}${piece.outlineD}`} fillRule="evenodd" />}
      {piece.cutD !== '' && <path className="pt-cut" d={piece.cutD} vectorEffect="non-scaling-stroke" />}
      <path className="pt-fill" d={piece.outlineD} vectorEffect="non-scaling-stroke" />
      {piece.fold !== null && <path className="pt-edge pt-fold" d={piece.foldD} vectorEffect="non-scaling-stroke" data-testid={`extra-fold-${piece.key}`} />}
      {foldAt !== null && (
        <text className="pt-fold-label" data-testid={`extra-fold-label-${piece.key}`} transform={`translate(${foldAt[0]} ${foldAt[1]}) rotate(${turn.along}) scale(${1 / scale})`} textAnchor="middle" dominantBaseline="central">
          {strings.table.foldMark}
        </text>
      )}
      {piece.notchD !== '' && <path className="pt-notch" d={piece.notchD} vectorEffect="non-scaling-stroke" data-testid={`extra-notches-${piece.key}`} />}
      {size !== null && !crowded && (
        <text className="pt-label" data-testid={`extra-name-${piece.key}`} transform={`translate(${at[0]} ${at[1]}) scale(${1 / scale})${turn.flat}`} textAnchor="middle" style={{ fontSize: size }}>
          {joined ? `${piece.letter} · ${name}` : name}
        </text>
      )}
      {along !== null && (
        <text
          className="pt-label"
          data-testid={`extra-name-${piece.key}`}
          transform={`translate(${piece.centre[0]} ${piece.centre[1]}) rotate(${turn.along}) scale(${1 / scale})`}
          textAnchor="middle"
          dominantBaseline="central"
          style={{ fontSize: along }}
        >
          {inLine ? `${piece.letter} · ${alongName}` : alongName}
        </text>
      )}
      {(!joined || crowded) && !inLine && (
        <text className="pt-letter" transform={`translate(${letterAt[0]} ${letterAt[1]}) scale(${1 / scale})${turn.flat}`} textAnchor="middle" dominantBaseline="central" fontSize={13}>
          {piece.letter}
        </text>
      )}
    </g>
  );
}

/**
 * A piece to cut that is no region of the body, the waistband (M8-T18) or a cuff (M10): drawn as the others, with the line
 * it is folded along, its notches, its name along it and its letter by the edge sewn to the garment. A tap
 * on it is a tap on that edge, so its switch and its height are at hand. The shield of a fly is drawn so too: it
 * is cut whole and folded after, so it must not say "piega" as a piece cut on the fold does. `lying`: the
 * table is on its side, what is written stays the right way up.
 */
export function ExtraPiece({ piece, scale, lying = false }: { piece: ExtraPath; scale: number; lying?: boolean }) {
  const turn = turnOf(piece.turned, lying);
  // The name runs along the piece, in the half without the letter; on a piece too narrow on screen only its
  // first word, over the fold and clear of the letter. A short one takes the first word too.
  const half = (piece.sizeMm[0] / 2) * scale;
  const wide = half >= 16;
  const name = wide && nameSize(piece.name.length, piece.sizeMm[1], scale) !== null ? piece.name : (piece.name.split(/[,:]/)[0] ?? '');
  const fit = nameSize(name.length, piece.sizeMm[1] * (wide ? 1 : 0.4), scale);
  const size = fit === null || half < 7 ? null : Math.min(fit, Math.max(MIN_TEXT_PX, half * 0.7));
  const at = [piece.centre[0] - (wide ? piece.sizeMm[0] / 4 : 0), piece.centre[1] - (wide ? 0 : piece.sizeMm[1] / 4)];
  const hit = piece.sewnTo === null ? {} : { 'data-hit': 'edge', 'data-piece-id': piece.sewnTo.piece, 'data-curve': piece.sewnTo.curve };
  const frame = {
    className: 'pt-piece pt-extra',
    'data-testid': `table-extra-${piece.key}`,
    'data-cut': piece.cutD !== '',
    transform: `translate(${piece.atMm[0]} ${piece.atMm[1]})${piece.turned ? ' rotate(90)' : ''}`,
    ...hit,
  };
  // The casing of an elastic is folded down its middle as a waistband is: drawn as a facing, its name, the word of
  // the fold and its letter would lie one over the other on that line.
  if (piece.kind !== 'waistband' && piece.kind !== 'cuff' && piece.kind !== 'flyShield' && piece.kind !== 'casing') return <FacingPiece piece={piece} scale={scale} frame={frame} turn={turn} />;
  return (
    <g {...frame}>
      {piece.cutD !== '' && <path className="pt-cutband" d={`${piece.cutD}${piece.outlineD}`} fillRule="evenodd" />}
      {piece.cutD !== '' && <path className="pt-cut" d={piece.cutD} vectorEffect="non-scaling-stroke" />}
      <path className="pt-fill" d={piece.outlineD} vectorEffect="non-scaling-stroke" />
      <path className="pt-edge pt-fold" d={piece.foldD} vectorEffect="non-scaling-stroke" data-testid={`extra-fold-${piece.key}`} />
      {piece.notchD !== '' && <path className="pt-notch" d={piece.notchD} vectorEffect="non-scaling-stroke" data-testid={`extra-notches-${piece.key}`} />}
      {size !== null && (
        <text
          className="pt-label"
          data-testid={`extra-name-${piece.key}`}
          transform={`translate(${at[0]} ${at[1]}) rotate(${turn.along}) scale(${1 / scale})`}
          textAnchor="middle"
          dominantBaseline="central"
          style={{ fontSize: size }}
        >
          {name}
        </text>
      )}
      <text className="pt-letter" transform={`translate(${piece.letterAt[0]} ${piece.letterAt[1]}) scale(${1 / scale})${turn.flat}`} x={-Math.min(12, half / 2)} textAnchor="middle" dominantBaseline="central" fontSize={13}>
        {piece.letter}
      </text>
    </g>
  );
}
