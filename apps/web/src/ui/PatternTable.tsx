import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { fitSheets, fitView, followPiece, paperRect, rulerFor, TablePointerController, type TableView, viewTransform } from '../input/tablePanZoom';
import { dragText, EdgeGesture, hitOf, pressedAt, shorterHem, type DragInfo } from '../input/tablePointer';
import { FlounceTableDrag, type FlounceDragInfo } from '../input/flounceGesture';
import { useClient, useCoreSlice } from '../core/react';
import { clientGestureLocked } from './gestureLock';
import { useGuideStep } from './Guide';
import { CentreRow, DragChip, EdgeReadout, GatherRow } from './EdgeReadout';
import { HemHandle, PatternPiece, SlitHandles, SpreadGrips, ZipSliders } from './PatternPiece';
import { Icon } from './Icon';
import { createPathMemo, edgeReadout, foldLabelOf, litEdges, namePlace, nameSize, foldPlace, pieceColor, refusedPiece, seamLabels, selectedLetters, spreadHandles, statusLine, thinLabels, type PiecePath, type ScreenRect } from './patternLogic';
import { bandLabels, extraPaths } from './bandLogic';
import { ExtraPiece } from './ExtraPiece';
import { flyLabels, flyPaths } from './flyLogic';
import { lapLabels, lapPaths } from './lapLogic';
import { pocketLabels, pocketState, pocketStretches } from './pocketLogic';
import { FlounceGrips, FlounceRow } from './FlounceRow';
import { depthText, heldFlounce, flounceGrip, gripRoom, wavesText } from './flounceLogic';
import { EdgeTools } from './EdgeTools';
import { EdgeList } from './KeyPath';
import { selectEdge } from './printLogic';
import { SewCentre } from './SewCentre';
import { CopiesSwitch } from './PiecesBar';
import { pieceLabel } from './piecesLogic';
import { hasSheets, placeOnSheets, sheetCells } from './printLogic';
import { SeamLabels } from './SeamLabels';
import { language } from '../i18n';
import { strings } from '../strings';
import { tightEdges } from './entryLogic';
import { slitGrips, slitState, slitStretches } from './slitLogic';
import { zipLength, zipSliders, zipStretches } from './zipLogic';

const NO_PATHS: PiecePath[] = [];
const DEFAULT_TABLE: readonly [number, number] = [600, 400];
/** The bar at the bottom of the panel with the ruler, the status line and "Inquadra", when the status is one line. */
const FOOT_PX = 44;
/** Air between the bar and the pieces: the handle of a hem hangs out of its piece. */
const FOOT_GAP_PX = 12;
/** Two rows on top for the selected edge and "Tagliare 2", reserved whenever there is a piece, so that selecting does not move the table. */
const TOOLS_PX = 106;
/** On a phone: the bar of one row at the bottom (52 px), one row of switches above it (52 px) and the handle of a hem hanging out of its piece (20 px), reserved always so that selecting does not move the table. */
const COMPACT_BAR_PX = 52;
const COMPACT_BOTTOM_PX = COMPACT_BAR_PX + 52 + 20;
/** On a phone the pieces start under the readout of the edge selected. */
const COMPACT_READOUT_PX = 40;
const COMPACT_TOP_PX = 8;
/** A sheet of the preview narrower than this has no room for its name, px. */
const CROWDED_SHEET_PX = 24;
/** Under this the names of the sheets fit, the letters and the handles of the pieces would lie over them. */
const NAMED_SHEET_PX = 40;

/**
 * The table of the Cartamodello mode: the flattened pieces side by side, drawn in SVG from the
 * geometry buffer of the core. The paths are rebuilt only when `pattern.revision` changes; panning
 * and zooming only change the transform of one group.
 *
 * On a phone (`compact`) the status line, the row of the selected edge, "Tagliare 2" and the legend
 * are not over the table: one row at the bottom holds the status in a line, "Inquadra" and `children`
 * ("Stampa"), and a tap on the status opens the rest in a sheet over the bottom of the table.
 */
export function PatternTable({ compact = false, children }: { compact?: boolean; children?: ReactNode }) {
  const client = useClient();
  const pattern = useCoreSlice('pattern');
  const pieces = useCoreSlice('pieces')?.pieces ?? [];
  const selection = useCoreSlice('interaction')?.selection ?? null;
  const guidedHem = useGuideStep()?.step?.done.kind === 'hemDropped';
  const geometry = client.getPatternGeometry();
  // Rebuilt only when the revision or the buffer object changes (the client replaces it with each revision).
  const memo = useRef<ReturnType<typeof createPathMemo>>(null);
  memo.current ??= createPathMemo();
  const tablePaths = pattern === null ? NO_PATHS : memo.current(pattern, geometry);
  // With the print preview on, the pieces are drawn where the sheets have them, and the view fits the sheets.
  const pages = hasSheets(pattern?.pages ?? null) ? (pattern?.pages ?? null) : null;
  const paths = useMemo(() => (pages === null ? tablePaths : placeOnSheets(tablePaths, pages)), [tablePaths, pages]);
  const extras = useMemo(() => extraPaths(pattern, geometry, pages), [pattern, geometry, pages]);
  const cells = useMemo(() => (pages === null ? [] : sheetCells(pages)), [pages]);

  const host = useRef<HTMLDivElement>(null);
  const svg = useRef<SVGSVGElement>(null);
  const [size, setSize] = useState<[number, number]>([0, 0]);
  // Where the user moved the view of the pieces, and that of the sheets of a print: new sheets are shown whole.
  const [tableManual, setTableManual] = useState<TableView | null>(null);
  const [sheetsManual, setSheetsManual] = useState<{ of: string; view: TableView } | null>(null);
  const sheetsKey = pages === null ? null : pages.sizeMm.join(' ');
  const manual = sheetsKey === null ? tableManual : sheetsManual?.of === sheetsKey ? sheetsManual.view : null;
  const setManual = (view: TableView | null) => {
    if (sheetsKey === null) setTableManual(view);
    else setSheetsManual(view === null ? null : { of: sheetsKey, view });
  };
  const tableMm = pages !== null ? pages.sizeMm : pattern !== null && pattern.tableMm[0] > 0 && pattern.tableMm[1] > 0 ? pattern.tableMm : DEFAULT_TABLE;
  // The bar at the bottom covers the panel and grows with a long status line: the table fits above it.
  const footRef = useRef<HTMLDivElement>(null);
  const [footHeight, setFootHeight] = useState(FOOT_PX);
  // The row of the selected edge and "Tagliare 2" wraps on a narrow panel: the table fits below it.
  const toolsRef = useRef<HTMLDivElement>(null);
  const [toolsBottom, setToolsBottom] = useState(0);
  // The print preview is only looked at: no rows of tools over it, so that the sheets get the height of the panel.
  const insetTop = compact ? (pages === null ? COMPACT_READOUT_PX : COMPACT_TOP_PX) : Math.max(pages !== null ? COMPACT_TOP_PX : pattern !== null && pattern.pieces.length > 0 ? TOOLS_PX : 0, toolsBottom > 0 ? toolsBottom + 6 : 0);
  const insetBottom = compact ? (pages === null ? COMPACT_BOTTOM_PX : COMPACT_BAR_PX + 8) : footHeight + FOOT_GAP_PX;
  const grip = useMemo(() => (pages === null ? flounceGrip(pattern, geometry) : null), [pattern, geometry, pages]);
  const fitted = useMemo(
    () => {
      const insets = { top: insetTop, bottom: insetBottom };
      if (pages !== null) return fitSheets(tableMm, size[0], size[1], insets);
      const plain = fitView(tableMm, size[0], size[1], insets);
      const right = gripRoom(grip, plain, size[0]);
      return right > 0 ? fitView(tableMm, size[0], size[1], { ...insets, right }) : plain;
    },
    [tableMm[0], tableMm[1], size[0], size[1], insetTop, insetBottom, grip, pages === null], // eslint-disable-line react-hooks/exhaustive-deps
  );
  const [details, setDetails] = useState(false);
  // While a margin or a hem is dragged the view holds still: the table may grow under the finger
  // (a longer hem), and a view fitted again would move the edge away from it. Fitted again at the end.
  const [held, setHeld] = useState<TableView | null>(null);
  const view = manual ?? held ?? fitted;
  const lying = view.turned === true;
  // Many sheets on a small panel: their names and the handles would cover the pieces they are of.
  const sheetPx = Math.min(...cells.map((c) => (c.maxMm[0] - c.minMm[0]) * view.scale));
  const crowded = sheetPx < CROWDED_SHEET_PX ? 'all' : sheetPx < NAMED_SHEET_PX ? 'letters' : undefined;

  const ringSewnTo = extras.find((x) => x.kind === 'flounce')?.sewnTo ?? null;
  const live = useRef({ view, selection, pieces, tablePaths, paths, grip, ringSewnTo, setManual });
  live.current = { view, selection, pieces, tablePaths, paths, grip, ringSewnTo, setManual };
  const [drag, setDrag] = useState<DragInfo | null>(null);
  const [flounceDrag, setFlounceDrag] = useState<FlounceDragInfo | null>(null);

  useEffect(() => {
    const el = host.current;
    if (el === null) return;
    const observer = new ResizeObserver((entries) => {
      const r = entries[entries.length - 1]?.contentRect;
      if (r) setSize([r.width, r.height]);
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    const el = svg.current;
    if (el === null) return;
    let pending: TableView | null = null;
    let raf = 0;
    let dragPending: DragInfo | null = null;
    let dragRaf = 0;
    const edge = new EdgeGesture(
      client,
      () => pending ?? live.current.view,
      (d) => {
        // The number beside the finger follows it once per animation frame; its end shows at once.
        if (d !== null && dragPending === null) setHeld(live.current.view);
        dragPending = d;
        if (d === null) {
          cancelAnimationFrame(dragRaf);
          dragRaf = 0;
          setDrag(null);
          setHeld(null);
        } else if (dragRaf === 0) {
          dragRaf = requestAnimationFrame(() => {
            dragRaf = 0;
            setDrag(dragPending);
          });
        }
      },
      (piece) => {
        // From where the sheets draw the piece to where the table has it.
        const from = live.current.paths.find((p) => p.id === piece)?.atMm;
        const to = live.current.tablePaths.find((p) => p.id === piece)?.atMm;
        return from === undefined || to === undefined ? [0, 0] : [to[0] - from[0], to[1] - from[1]];
      },
    );
    let flounceHeld = false;
    const flounce = new FlounceTableDrag(
      client,
      () => pending ?? live.current.view,
      () => live.current.grip,
      (d) => {
        // The view holds still, as for an edge: the rings grow and the table with them.
        if ((d !== null) !== flounceHeld) setHeld(d === null ? null : live.current.view);
        flounceHeld = d !== null;
        setFlounceDrag(d);
      },
      () => {
        const to = live.current.ringSewnTo;
        if (to !== null) selectEdge(client, to.piece, to.curve);
      },
    );
    const controller = new TablePointerController({
      edge: {
        start: (hit, p) => (hit.flounce === undefined ? edge.start(hit, p) : flounce.start(hit, p)),
        move: (p) => (flounce.active ? flounce : edge).move(p),
        end: (p) => (flounce.active ? flounce : edge).end(p),
        cancel: () => (flounce.active ? flounce : edge).cancel(),
      },
      getView: () => pending ?? live.current.view,
      setView: (v) => {
        pending = v;
        if (raf === 0)
          raf = requestAnimationFrame(() => {
            raf = 0;
            if (pending !== null) live.current.setManual(pending);
            pending = null;
          });
      },
      hitAt: (target, p) => hitOf(pressedAt(target, p, (x, y) => document.elementsFromPoint(x, y))),
      tap: (hit, p) => {
        if (clientGestureLocked(client)) return;
        const { target } = hit;
        if (target.type === 'piece') client.dispatch({ type: 'selectPiece', id: target.piece });
        else if (target.type === 'none') {
          if (live.current.selection !== null) client.dispatch({ type: 'deselect' });
        } else edge.tap(hit, p); // an edge that cannot be dragged: the core selects it
      },
    });
    const detach = controller.attach(el);
    // Esc gives up the drag of an edge, a zip or a slit; before the shortcuts, for which it would clear the selection.
    const escape = (e: KeyboardEvent): void => {
      if (e.key !== 'Escape' || !(edge.active || flounce.active)) return;
      e.preventDefault();
      edge.cancel();
      flounce.cancel();
    };
    window.addEventListener('keydown', escape, true);
    return () => {
      window.removeEventListener('keydown', escape, true);
      detach();
      edge.cancel();
      edge.dispose();
      flounce.dispose();
      cancelAnimationFrame(raf);
      cancelAnimationFrame(dragRaf);
    };
  }, [client]);

  const dragging = drag !== null;
  // Zoomed in on the piece selected, the view goes with it to its new place.
  const heldId = selection?.type === 'piece' ? selection.id : selection?.type === 'edge' ? selection.piece : null;
  const heldAt = pages === null && !dragging && flounceDrag === null ? tablePaths.find((p) => p.id === heldId)?.atMm : undefined;
  const lastAt = useRef<{ id: number; at: readonly [number, number] } | null>(null);
  useLayoutEffect(() => {
    if (heldId === null || heldAt === undefined) {
      if (heldId === null) lastAt.current = null;
      return;
    }
    const was = lastAt.current;
    lastAt.current = { id: heldId, at: heldAt };
    if (was?.id === heldId && (was.at[0] !== heldAt[0] || was.at[1] !== heldAt[1])) setTableManual((v) => (v === null ? null : followPiece(v, was.at, heldAt)));
  }, [heldId, heldAt?.[0], heldAt?.[1]]); // eslint-disable-line react-hooks/exhaustive-deps
  const mode = useCoreSlice('interaction')?.mode ?? 'pattern';
  const guide = useCoreSlice('guide');
  const line = useMemo(
    () => statusLine(pattern?.pieces ?? [], pieces, selection, pattern?.seams ?? [], dragging, shorterHem(pattern?.pieces ?? [], drag)),
    [pattern, pieces, selection, dragging, drag, language],
  );
  const refused = refusedPiece(pattern?.pieces ?? [], selection);
  // A refusal on the fold another place already says is only signalled here.
  const onFold = refused?.refused?.type === 'notOnFold';
  const saysFold = onFold && foldPlace(mode, pattern, guide) === 'table';
  const status = useMemo(
    () => (line !== null && refused !== undefined && onFold && !saysFold ? { ...line, text: `${pieceLabel(pieces, refused.id)}: ${strings.table.foldShort}` } : line),
    [line, refused, onFold, saysFold, pieces, language],
  );
  const lit = useMemo(() => litEdges(pattern, selection), [pattern, selection]);
  const readout = useMemo(() => (pattern === null ? null : edgeReadout(pattern, paths, selection)), [pattern, paths, selection, language]);
  // The name of each piece, smaller to fit its width on screen, none if it cannot be read.
  const names = useMemo(() => {
    const out = new Map<number, { text: string; size: number; x: number; y: number; rect: ScreenRect }>();
    for (const p of paths) {
      const text = `${pieceLabel(pieces, p.id)}${p.copies === 'mirroredPair' ? ` ${strings.table.copiesMark}` : ''}`;
      const size = nameSize(text.length, p.sizeMm[lying ? 1 : 0], view.scale);
      if (size === null) continue;
      // Inside the outline: a grain line near an edge would put half the name over it.
      const box = [(size * 0.56 * text.length + 12) / view.scale, size / view.scale] as const;
      const [x, y] = namePlace(p, box[lying ? 1 : 0], box[lying ? 0 : 1]);
      const cx = (p.atMm[0] + x) * view.scale;
      const cy = (p.atMm[1] + y) * view.scale;
      const [w, h] = [text.length * size * 0.65, size * 1.2];
      const rect: ScreenRect = lying ? [cx - h * 0.3, cy - w / 2, cx + h * 0.8, cy + w / 2] : [cx - w / 2, cy - h * 0.8, cx + w / 2, cy + h * 0.3];
      out.set(p.id, { text, size, x, y, rect });
    }
    return out;
  }, [paths, pieces, view.scale, lying, language]);
  const nameRects = useMemo(() => [...names.values()].map((n) => n.rect), [names]);
  // While the side seam of a pocket is selected its letter wins over its neighbours, as those of a selected seam.
  const pocket = useCoreSlice('interaction')?.pocket;
  const pocketLetters = useMemo(() => pocketState(pocket, pattern)?.on === true ? pocketLabels(pattern, paths, geometry, view.scale).map((l) => l.letter) : [], [pocket, pattern, paths, geometry, view.scale]);
  const closure = useCoreSlice('interaction')?.closure ?? null;
  const flyLetters = useMemo(() => (closure?.fly === true ? flyLabels(pattern, paths, geometry, view.scale).map((l) => l.letter) : []), [closure, pattern, paths, geometry, view.scale]);
  const labels = useMemo(
    () => thinLabels([...seamLabels(pattern?.seams ?? [], paths, view.scale), ...bandLabels(pattern, paths, view.scale), ...pocketLabels(pattern, paths, geometry, view.scale), ...lapLabels(pattern, paths, view.scale), ...flyLabels(pattern, paths, geometry, view.scale)], view.scale, new Set([...selectedLetters(pattern, selection), ...pocketLetters, ...flyLetters]), [...names.values()].map((n) => n.rect)),
    [pattern, paths, view.scale, selection, names, pocketLetters, flyLetters],
  );
  const slit = useCoreSlice('interaction')?.slit ?? null;
  const zips = useMemo(() => zipStretches(pattern), [pattern]);
  const slits = useMemo(() => slitStretches(pattern), [pattern]);
  const grips = useMemo(() => slitGrips(pattern), [pattern]);
  const pockets = useMemo(() => pocketStretches(pattern), [pattern]);
  const laps = useMemo(() => lapPaths(pattern, geometry), [pattern, geometry]);
  const flies = useMemo(() => flyPaths(pattern, geometry), [pattern, geometry]);
  const tight = useMemo(() => tightEdges(pattern), [pattern]);
  const sliders = useMemo(() => zipSliders(pattern), [pattern]);
  const dragged = drag?.kind === 'zip' ? closure : drag?.kind === 'slit' ? slit : null;
  const dragLabel = drag === null ? '' : dragged?.on === true ? zipLength(dragged) : dragText(pattern?.pieces ?? [], drag);
  const flounced = heldFlounce(pattern);
  const flounceLabel = flounceDrag === null || flounced === null ? '' : flounceDrag.part === 'depth' ? depthText(flounced.depthMm) : wavesText(flounced.fullness);
  const selectedPieceId = selection?.type === 'piece' ? selection.id : selection?.type === 'edge' ? selection.piece : null;
  useEffect(() => {
    const el = footRef.current;
    if (compact || el === null) return;
    const observer = new ResizeObserver(() => setFootHeight(el.offsetHeight));
    observer.observe(el);
    return () => observer.disconnect();
  }, [compact]);
  const hasTools = pages === null && (readout !== null || selectedPieceId !== null || closure !== null);
  // A print that waits for the choice on a centre has the choice there, and nothing else.
  const centreOnly = pages !== null && onFold;
  useEffect(() => {
    const el = toolsRef.current;
    if (!(hasTools || centreOnly) || el === null) {
      setToolsBottom(0);
      return;
    }
    const observer = new ResizeObserver(() => setToolsBottom(el.offsetTop + el.offsetHeight));
    observer.observe(el);
    return () => observer.disconnect();
  }, [hasTools, centreOnly]);
  const selectedId = selection?.type === 'piece' ? selection.id : null;
  const selectedEdge = selection?.type === 'edge' ? selection : null;
  const ruler = rulerFor(view.scale);
  const gridId = useId();
  const minorId = `${gridId}-minor`;
  const majorId = `${gridId}-major`;
  const empty = paths.length === 0;
  const waiting = empty && pieces.some((p) => p.status.type === 'ok');
  const [tw, th] = tableMm;
  const fine = 10 * view.scale >= 6;

  return (
    <div ref={host} className="pt" data-testid="pattern-table" data-empty={empty} aria-label={strings.table.table}>
      <EdgeList />
      <svg ref={svg} className="pt-svg" data-crowded={crowded} role="img" aria-label={strings.table.table}>
        <defs>
          <pattern id={minorId} width="10" height="10" patternUnits="userSpaceOnUse">
            <path d="M10 0H0V10" className="pt-grid" fill="none" strokeOpacity={fine ? 0.05 : 0} strokeWidth={1 / view.scale} />
          </pattern>
          <pattern id={majorId} width="100" height="100" patternUnits="userSpaceOnUse">
            <path d="M100 0H0V100" className="pt-grid" fill="none" strokeOpacity={0.1} strokeWidth={1 / view.scale} />
          </pattern>
        </defs>
        <g transform={viewTransform(view)} data-lying={lying} style={{ '--inv': 1 / view.scale } as CSSProperties}>
          {pages === null ? (
            <>
              <rect className="pt-paper" {...paperRect(tableMm, view.scale)} />
              <rect className="pt-mat" x={0} y={0} width={tw} height={th} />
              <rect {...paperRect(tableMm, view.scale)} fill={`url(#${minorId})`} pointerEvents="none" />
              <rect {...paperRect(tableMm, view.scale)} fill={`url(#${majorId})`} pointerEvents="none" />
            </>
          ) : (
            <g data-testid="print-sheets-layer">
              {cells.map((c) => (
                <g key={c.key} data-testid={`sheet-${c.label}`} data-printed={c.printed}>
                  <rect className="pt-sheet" data-printed={c.printed} x={c.minMm[0]} y={c.minMm[1]} width={c.maxMm[0] - c.minMm[0]} height={c.maxMm[1] - c.minMm[1]} />
                </g>
              ))}
            </g>
          )}
          {paths.map((p) => (
            <PatternPiece
              key={p.id}
              piece={p}
              color={pieceColor(pieces, p.id)}
              selected={p.id === selectedId}
              selectedCurve={p.id === selectedEdge?.piece ? selectedEdge.curve : null}
              lit={lit.get(p.id)}
              showOther={pages === null}
              waveScale={p.edges.some((e) => e.wavePts !== null) ? view.scale : 0}
              zips={zips.get(p.id)}
              slits={slits.get(p.id)}
              pockets={pockets.get(p.id)}
              laps={laps.get(p.id)}
              flies={flies.get(p.id)}
              tight={pages === null ? tight.get(p.id) : undefined}
            />
          ))}
          {extras.map((x) => (
            <ExtraPiece key={x.key} piece={x} scale={view.scale} lying={lying} />
          ))}
          <SeamLabels labels={labels} scale={view.scale} lying={lying} />
          {paths.map((p) => (
            <g key={p.id} pointerEvents="none">
              {names.get(p.id) !== undefined && (
                <text
                  className="pt-label"
                  data-stale={p.stale}
                  data-testid={`table-name-${p.id}`}
                  transform={`translate(${p.atMm[0] + (names.get(p.id)?.x ?? p.nameAt[0])} ${p.atMm[1] + (names.get(p.id)?.y ?? p.nameAt[1])}) scale(${1 / view.scale})${lying ? ' rotate(90)' : ''}`}
                  textAnchor="middle"
                  style={{ fontSize: names.get(p.id)?.size }}
                >
                  {names.get(p.id)?.text}
                </text>
              )}
              {foldLabelOf(p, view.scale) !== null && (
                <text
                  className="pt-fold-label"
                  data-testid={`fold-label-${p.id}`}
                  transform={`translate(${foldLabelOf(p, view.scale)?.join(' ')}) rotate(${p.turned === true ? 0 : lying ? 90 : -90}) scale(${1 / view.scale})`}
                  textAnchor="middle"
                  dominantBaseline="central"
                >
                  {strings.table.foldMark}
                </text>
              )}
              {p.grain !== null && p.grain.lenMm * view.scale >= 150 && (
                <text
                  className="pt-grain-label"
                  transform={`translate(${p.atMm[0] + p.grain.to[0] + (p.grain.from[0] - p.grain.to[0]) * 0.68} ${p.atMm[1] + p.grain.to[1] + (p.grain.from[1] - p.grain.to[1]) * 0.68}) rotate(${p.turned === true ? 0 : lying ? 90 : -90}) scale(${1 / view.scale})`}
                  textAnchor="middle"
                  dy={-4}
                >
                  {strings.table.grain}
                </text>
              )}
            </g>
          ))}
          {paths.map((p) => (p.hem === null || p.stale ? null : <HemHandle key={p.id} piece={p} scale={view.scale} label={strings.table.hemHandle} guided={guidedHem} names={nameRects} />))}
          {pages === null &&
            selectedEdge !== null &&
            (() => {
              const owner = paths.find((p) => p.id === selectedEdge.piece);
              return owner === undefined ? null : (
                <SpreadGrips piece={owner} handles={spreadHandles(owner, selectedEdge.curve)} scale={view.scale} label={strings.table.spreadHandle} />
              );
            })()}
          {pages === null && <ZipSliders pieces={paths} sliders={sliders} scale={view.scale} label={strings.zip.slider} />}
          {pages === null && <SlitHandles pieces={paths} grips={grips} scale={view.scale} label={strings.slit.handle} />}
          {grip !== null && <FlounceGrips grip={grip} scale={view.scale} />}
          {pages !== null &&
            cells.map((c) => (
              <g
                key={c.key}
                className="pt-sheet-label"
                data-printed={c.printed}
                transform={`translate(${(lying ? c.maxMm[0] : c.minMm[0]) + (lying ? -3 : 3) / view.scale} ${c.minMm[1] + 3 / view.scale}) scale(${1 / view.scale})${lying ? ' rotate(90)' : ''}`}
              >
                <text x={1} y={9} style={{ fontSize: (c.maxMm[0] - c.minMm[0]) * view.scale < 60 ? 9 : 11 }}>
                  {c.label}
                </text>
              </g>
            ))}
        </g>
      </svg>
      {empty && (
        <p className="pt-hint" data-testid="pattern-hint">
          {waiting ? strings.table.flatteningHint : strings.table.emptyHint}
        </p>
      )}
      {drag !== null && dragLabel !== '' && <DragChip text={dragLabel} x={drag.x} y={drag.y} width={size[0]} />}
      {flounceDrag !== null && flounceLabel !== '' && <DragChip text={flounceLabel} x={flounceDrag.x} y={flounceDrag.y} width={size[0]} />}
      {compact ? (
        <>
          {details && (
            <div className="pt-sheet-details" data-testid="pattern-details" onPointerDown={(e) => e.stopPropagation()}>
              {status !== null && (
                <p className="pt-status-full" data-tone={status.tone} data-testid="pattern-status" role="status">
                  {status.text} {saysFold && <SewCentre piece={refused?.id} where="table" />}
                </p>
              )}
              {hasTools && (
                <div className="pt-tools-sheet" data-testid="pattern-tools">
                  {readout !== null && <EdgeReadout text={readout} />}
                  <CentreRow />
                  <GatherRow className="pt-copies" />
                  {selectedPieceId !== null && <CopiesSwitch pieceId={selectedPieceId} className="pt-copies" />}
                </div>
              )}
              <LegendList fly={flies.size > 0} />
            </div>
          )}
          {!details && pages === null && readout !== null && (
            <p className="pt-readout pt-readout-top" data-testid="edge-readout-top" role="status">
              {readout}
            </p>
          )}
          {/* A centre not sewn: the choice in sight, not only behind the details of the bar. */}
          {!details && pages === null && <CentreRow className="pt-centre-top" unsewnOnly />}
          {!details && centreOnly && <CentreRow className="pt-centre-top" />}
          {!details && pages === null && <EdgeTools place="table" className="edge-tools-phone" />}
          {/* The two switches of a seam take the place of the ruler. */}
          {!details && pages === null && slitState(slit) === null && (
            <div className="pt-ruler" data-testid="pattern-ruler" aria-hidden="true" style={{ bottom: COMPACT_BAR_PX + 8 }}>
              <span className="pt-ruler-label">{ruler.label}</span>
              <span className="pt-ruler-bar" style={{ width: ruler.px }} />
            </div>
          )}
          <div className="pt-bar" data-testid="pattern-bar">
            <button
              className="pt-bar-status"
              data-tone={status?.tone ?? 'info'}
              data-testid="pattern-details-toggle"
              aria-expanded={details}
              onClick={() => setDetails(!details)}
            >
              <span className="pt-bar-text">{status?.text ?? readout ?? strings.table.details}</span>
            </button>
            <button className="pt-fit-inline" data-testid="pattern-fit" title={strings.table.fit} onClick={() => setManual(null)}>
              {strings.table.fitShort}
            </button>
            {children}
          </div>
        </>
      ) : (
        <>
          {centreOnly && (
            <div ref={toolsRef} className="pt-tools" style={{ top: 10 }} data-testid="pattern-tools">
              <CentreRow />
            </div>
          )}
          {hasTools && (
            <div ref={toolsRef} className="pt-tools" style={{ top: 10 }} data-testid="pattern-tools">
              <EdgeTools
                place="table"
                centre
                before={readout !== null && <EdgeReadout text={readout} />}
                after={
                  <>
                    <GatherRow className="pt-copies" />
                    {selectedPieceId !== null && <CopiesSwitch pieceId={selectedPieceId} className="pt-copies" note={selectedEdge === null} />}
                  </>
                }
              />
            </div>
          )}
          <div ref={footRef} className="pt-foot">
            <div className="pt-ruler" data-testid="pattern-ruler" aria-hidden="true">
              <span className="pt-ruler-bar" style={{ width: ruler.px }} />
              <span className="pt-ruler-label">{ruler.label}</span>
            </div>
            {status !== null && (
              <p className="pt-status" data-tone={status.tone} data-testid="pattern-status" role="status">
                {status.text} {saysFold && <SewCentre piece={refused?.id} where="table" />}
              </p>
            )}
            <div className="pt-foot-end">
              <Legend fly={flies.size > 0} />
              <button className="quiet icon" data-testid="pattern-fit" title={strings.table.fit} aria-label={strings.table.fit} onClick={() => setManual(null)}>
                <Icon name="fit" />
              </button>
            </div>
          </div>
        </>
      )}
    </div>
  );
}

/** The key of the lines: a button in the bar at the bottom, that opens it upwards over the table. */
function Legend({ fly }: { fly: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="pt-legend" data-testid="pattern-legend">
      {open && <LegendList fly={fly} />}
      <button className="pt-legend-toggle quiet" aria-expanded={open} data-testid="pattern-legend-toggle" onClick={() => setOpen(!open)}>
        {strings.table.legend}
      </button>
    </div>
  );
}

/** The list of the lines of the table, with a sample of each; that of a fly only with one. */
export function LegendList({ fly = false }: { fly?: boolean }) {
  const line = (stroke: string, width: number, dash?: string) => (
    <svg viewBox="0 0 26 8" aria-hidden="true">
      <path d="M1 4H25" style={{ stroke, strokeWidth: width }} strokeDasharray={dash} fill="none" />
    </svg>
  );
  return (
    <ul className="pt-legend-list">
      <li>{line('var(--ink)', 1.8)}{strings.table.legendCut}</li>
      <li>{line('var(--ink-2)', 1, '4 3')}{strings.table.legendSeam}</li>
      <li>{line('var(--ink)', 1.3, '6 4')}{strings.table.legendDart}</li>
      <li>
        <svg viewBox="0 0 26 8" aria-hidden="true">
          <path d="M13 0V8" style={{ stroke: 'var(--ink)' }} strokeWidth={2} fill="none" />
        </svg>
        {strings.table.legendNotch}
      </li>
      <li>{line('var(--accent)', 1.8, '9 3 2 3')}{strings.table.legendFold}</li>
      {fly && <li data-testid="legend-fly">{line('var(--zip)', 1.6, '5 3')}{strings.fly.stitch}</li>}
      <li>{line('#b87900', 2)}{strings.table.legendWarn}</li>
    </ul>
  );
}
