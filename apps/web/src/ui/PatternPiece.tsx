import type { FlyPath } from './flyLogic';
import type { LapPath } from './lapLogic';
import { memo, type CSSProperties } from 'react';
import { hemGripAt, isWarning, waveData, type PiecePath, type ScreenRect, type SpreadHandle } from './patternLogic';
import type { SlitGrip } from './slitLogic';
import type { ZipSlider, ZipStretch } from './zipLogic';

/**
 * One piece on the table, drawn like a pattern: the cut line (solid, heavier) outside, the seam line
 * (thin, dashed) inside, the band of the margin between them, the notches and the grain line. Every
 * part that can be touched says what it is in `data-` attributes (`hitOf`): the band of an edge is a
 * wide transparent stroke along its seam line under the fill, so the margin of every edge can be
 * taken and dragged; a thin stroke over the seam line selects the edge, and on the hem it is what
 * lengthens it.
 *
 * It only depends on its path data, colour and flags, so the memo keeps React from touching its
 * elements while the table is panned or zoomed (the widths that follow the zoom come from the CSS
 * variable `--inv` on the group above).
 */
export const PatternPiece = memo(function PatternPiece({
  piece,
  color,
  selected,
  selectedCurve,
  lit,
  showOther = true,
  waveScale = 0,
  zips,
  slits,
  pockets,
  laps,
  flies,
  tight,
}: {
  piece: PiecePath;
  color: string;
  selected: boolean;
  /** The curve of the selected edge of this piece, if one is selected. */
  selectedCurve: number | null;
  /** The edges lit with the selected edge: its own stretches, or the ones sewn to it (`litEdges`). */
  lit: readonly number[] | undefined;
  /** Draw the other half of a piece on the fold: on the table, not on the sheets of a print (the print has the half only). */
  showOther?: boolean;
  /** Zoom of the table (px per mm) for the wave of a gathered edge; 0 when the piece has none, so the zoom does not redraw it. */
  waveScale?: number;
  /** The stretches of its edges that a zip opens. */
  zips?: readonly ZipStretch[];
  /** The stretches of its edges that a slit leaves open. */
  slits?: readonly ZipStretch[];
  /** The stretches of its edges a pocket is sewn to. */
  pockets?: readonly ZipStretch[];
  /** The laps of its buttoned centres, with buttonholes and buttons. */
  laps?: readonly LapPath[];
  /** The topstitching of the fly over its zip. */
  flies?: readonly FlyPath[];
  /** Its edges on the border the body does not pass (`tightEdges`). */
  tight?: readonly number[];
}) {
  const style = { '--piece': color } as CSSProperties;
  const hasCut = piece.cutD !== '';
  return (
    <g
      className="pt-piece"
      style={style}
      data-testid={`table-piece-${piece.id}`}
      data-piece-id={piece.id}
      data-selected={selected}
      data-stale={piece.stale}
      data-cut={hasCut}
      data-fold={piece.fold !== null}
      data-issue={piece.issue !== null && isWarning(piece.issue) ? piece.issue : undefined}
      data-note={piece.issue === 'loose' || piece.issue === 'snug' ? piece.issue : undefined}
      transform={`translate(${piece.atMm[0]} ${piece.atMm[1]})${piece.turned === true ? ' rotate(90)' : ''}`}
    >
      {piece.edges.map((e) =>
        e.kind === 'dart' || e.kind === 'fold' ? null : (
          <path
            key={`b${e.index}`}
            className="pt-band"
            d={e.d}
            data-hit="margin"
            data-curve={e.curve}
            data-testid={`margin-${piece.id}-${e.curve}`}
            data-active={selectedCurve === e.curve}
            style={{ '--w': e.allowanceMm * 2 } as CSSProperties}
          />
        ),
      )}
      {hasCut && <path className="pt-cutband" d={`${piece.cutD}${piece.outlineD}`} fillRule="evenodd" />}
      {hasCut && <path className="pt-cut" d={piece.cutD} vectorEffect="non-scaling-stroke" data-testid={`cut-${piece.id}`} />}
      {showOther && piece.unfoldedD !== '' && (
        <path className="pt-other" d={piece.unfoldedD} vectorEffect="non-scaling-stroke" data-testid={`other-half-${piece.id}`} />
      )}
      <path className="pt-fill" d={piece.outlineD} vectorEffect="non-scaling-stroke" />
      {piece.edges.map((e) =>
        e.kind === 'fold' ? <path key={`f${e.index}`} className="pt-edge pt-fold" d={e.d} vectorEffect="non-scaling-stroke" data-testid={`fold-${piece.id}-${e.index}`} /> : null,
      )}
      {piece.edges.map((e) =>
        e.kind === 'dart' ? <path key={`d${e.index}`} className="pt-edge pt-dart" d={e.d} vectorEffect="non-scaling-stroke" /> : null,
      )}
      {piece.notchD !== '' && <path className="pt-notch" d={piece.notchD} vectorEffect="non-scaling-stroke" />}
      {piece.grain !== null && <path className="pt-grain" d={piece.grain.d} vectorEffect="non-scaling-stroke" />}
      {laps?.map((l) => (
        <g key={`a${l.edge}`} className="pt-lap" data-testid={`lap-${piece.id}-${l.edge}`}>
          <path className="pt-lap-strip" d={l.stripD} vectorEffect="non-scaling-stroke" />
          <path className="pt-lap-hole" d={l.holesD} vectorEffect="non-scaling-stroke" />
          {l.buttons.map(([x, y]) => (
            <circle key={`${x} ${y}`} className="pt-lap-button" cx={x} cy={y} r={l.radiusMm} vectorEffect="non-scaling-stroke" />
          ))}
        </g>
      ))}
      {flies?.map((f) => (
        <path key={`j${f.key}`} className="pt-fly" d={f.d} vectorEffect="non-scaling-stroke" data-testid={`fly-${piece.id}`} />
      ))}
      {tight?.map((k) => {
        const d = piece.edges[k]?.d;
        return d === undefined ? null : <path key={`t${k}`} className="pt-edge pt-tight" d={d} vectorEffect="non-scaling-stroke" data-testid={`tight-${piece.id}-${k}`} />;
      })}
      {lit !== undefined &&
        piece.edges.map((e) =>
          lit.includes(e.index) ? (
            <path
              key={`s${e.index}`}
              className="pt-edge pt-edge-on"
              d={e.d}
              vectorEffect="non-scaling-stroke"
              data-testid={`edge-lit-${piece.id}-${e.index}`}
            />
          ) : null,
        )}
      {piece.edges.map((e) =>
        e.wavePts === null || waveScale <= 0 ? null : (
          <path
            key={`w${e.index}`}
            className="pt-edge pt-gather"
            d={waveData(e.wavePts, waveScale)}
            vectorEffect="non-scaling-stroke"
            data-testid={`gather-${piece.id}-${e.index}`}
          />
        ),
      )}
      {zips?.map((z) => {
        const d = piece.edges[z.edge]?.d;
        return d === undefined ? null : <path key={`z${z.edge}`} className="pt-zip" d={d} strokeDasharray={z.dash} data-testid={`zip-${piece.id}-${z.edge}`} />;
      })}
      {slits?.map((z) => {
        const d = piece.edges[z.edge]?.d;
        return d === undefined ? null : <path key={`o${z.edge}`} className="pt-slit" d={d} strokeDasharray={z.dash} data-testid={`slit-${piece.id}-${z.edge}`} />;
      })}
      {pockets?.map((z) => {
        const d = piece.edges[z.edge]?.d;
        return d === undefined ? null : <path key={`p${z.edge}`} className="pt-pocket" d={d} strokeDasharray={z.dash} data-testid={`pocket-${piece.id}-${z.edge}`} />;
      })}
      {piece.edges.map((e) => (
        <path
          key={`e${e.index}`}
          className="pt-edge-hit"
          d={e.d}
          vectorEffect="non-scaling-stroke"
          data-hit="edge"
          data-curve={e.curve}
          data-grab={e.hem}
          data-testid={`edge-${piece.id}-${e.index}`}
        />
      ))}
    </g>
  );
});

/**
 * The handle on the hem: a small round grip just outside the hem line, with a chevron down, that
 * says this edge can be dragged down to lengthen it. It keeps its size on screen at any zoom
 * (`scale` is the zoom of the table) and is part of the hem for `hitOf`. `guided` lights it while the
 * guide asks for the hem. `names`: where the names of the pieces are on screen, which it does not cover.
 */
export function HemHandle({ piece, scale, label, guided = false, names = [] }: { piece: PiecePath; scale: number; label: string; guided?: boolean; names?: readonly ScreenRect[] }) {
  const hem = piece.hem === null ? undefined : piece.edges[piece.hem];
  const at = hemGripAt(piece, scale, names);
  if (hem === undefined || at === null) return null;
  const [x, y] = at;
  return (
    <g
      className="pt-handle"
      transform={`translate(${x} ${y}) scale(${1 / scale})`}
      data-hit="edge"
      data-grab="true"
      data-piece-id={piece.id}
      data-curve={hem.curve}
      data-guide={guided}
      data-testid={`hem-handle-${piece.id}`}
    >
      <title>{label}</title>
      <circle className="pt-handle-hit" r={24} />
      <circle className="pt-handle-dot" r={12} />
      <path className="pt-handle-arrow" d="M-5 -2.5L0 3L5 -2.5M-5 4.5H5" />
    </g>
  );
}

/**
 * The two handles at the ends of the selected edge that can be opened: a round grip just beyond
 * each end, on the line of the edge, with an arrow along it. Pulling one opens the edge: the
 * pointer goes to the core, which draws the opening. Like the hem handle it keeps its size on
 * screen at any zoom, and for `hitOf` it is a target of its own (`data-hit="spread"`).
 */
export function SpreadGrips({ piece, handles, scale, label }: { piece: PiecePath; handles: readonly SpreadHandle[]; scale: number; label: string }) {
  return (
    <>
      {handles.map((h) => {
        const x = piece.atMm[0] + h.at[0] + h.out[0] * (24 / scale);
        const y = piece.atMm[1] + h.at[1] + h.out[1] * (24 / scale);
        const angle = (Math.atan2(h.out[1], h.out[0]) * 180) / Math.PI;
        return (
          <g
            key={h.end}
            className="pt-handle pt-spread"
            transform={`translate(${x} ${y}) scale(${1 / scale})`}
            data-hit="spread"
            data-grab="true"
            data-piece-id={h.piece}
            data-curve={h.curve}
            data-end={h.end}
            data-testid={`spread-handle-${h.piece}-${h.end}`}
          >
            <title>{label}</title>
            <circle className="pt-handle-hit" r={24} />
            <circle className="pt-handle-dot" r={12} />
            <path className="pt-handle-arrow" transform={`rotate(${angle})`} d="M-5 0H5M2 -3L5.5 0L2 3" />
          </g>
        );
      })}
    </>
  );
}

/**
 * The slider of a zip on a seam: a grip on the line, as the slider on the body, with the pull that hangs
 * along the seam. Dragged, the zip is longer or shorter; two taps take it away. It keeps its size on
 * screen at any zoom.
 */
export function ZipSliders({ pieces, sliders, scale, label }: { pieces: readonly PiecePath[]; sliders: readonly ZipSlider[]; scale: number; label: string }) {
  return (
    <>
      {sliders.map((s) => {
        const owner = pieces.find((p) => p.id === s.piece);
        if (owner === undefined) return null;
        const angle = (Math.atan2(s.along[1], s.along[0]) * 180) / Math.PI;
        return (
          <g
            key={`${s.piece}-${s.curve}-${s.along[1] > 0 ? 'a' : 'b'}`}
            className="pt-handle pt-slider"
            transform={`translate(${owner.atMm[0] + s.at[0]} ${owner.atMm[1] + s.at[1]}) scale(${1 / scale})`}
            data-hit="zip"
            data-grab="true"
            data-piece-id={s.piece}
            data-curve={s.curve}
            data-testid={`zip-slider-${s.piece}`}
          >
            <title>{label}</title>
            <circle className="pt-handle-hit" r={24} />
            <circle className="pt-slider-dot" r={11} />
            <path className="pt-handle-arrow" transform={`rotate(${angle})`} d="M-2.5 -3L-6 0L-2.5 3M2.5 -3L6 0L2.5 3" />
          </g>
        );
      })}
    </>
  );
}

/**
 * The handle of a slit: a ring on the seam where the sewing starts, and beside it, inside the piece, a square
 * grip with the slit drawn on it, open towards the hem. Off the line, so that it never lies under the slider of a
 * zip of the same seam, and never off the table; of another shape and colour. Dragged, the slit is higher or lower; two taps take it away.
 */
export function SlitHandles({ pieces, grips, scale, label }: { pieces: readonly PiecePath[]; grips: readonly SlitGrip[]; scale: number; label: string }) {
  return (
    <>
      {grips.map((s) => {
        const owner = pieces.find((p) => p.id === s.piece);
        if (owner === undefined) return null;
        const [dx, dy] = [s.inward[0] * 26, s.inward[1] * 26];
        const angle = (Math.atan2(s.up[1], s.up[0]) * 180) / Math.PI + 90;
        return (
          <g key={`${s.piece}-${s.curve}-${s.up[1] > 0 ? 'a' : 'b'}-${s.inward[0] > 0 ? 'r' : 'l'}`} transform={`translate(${owner.atMm[0] + s.at[0]} ${owner.atMm[1] + s.at[1]}) scale(${1 / scale})`}>
            <path className="pt-slit-stem" d={`M0 0L${dx} ${dy}`} />
            <circle className="pt-slit-ring" r={5} />
            <g
              className="pt-handle pt-slider"
              transform={`translate(${dx} ${dy})`}
              data-hit="slit"
              data-grab="true"
              data-piece-id={s.piece}
              data-curve={s.curve}
              data-testid={`slit-handle-${s.piece}`}
            >
              <title>{label}</title>
              <circle className="pt-handle-hit" r={24} />
              <rect className="pt-slit-dot" x={-11} y={-11} width={22} height={22} rx={5} />
              <path className="pt-handle-arrow" transform={`rotate(${angle})`} d="M-4.5 5L0 -5L4.5 5" />
            </g>
          </g>
        );
      })}
    </>
  );
}
