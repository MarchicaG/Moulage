import type {
  AnchorsView,
  AvatarView,
  CentreKind,
  ClosureChip,
  ClosureKind,
  ClosureView,
  CollarProblem,
  Command,
  Copies,
  CuffProblem,
  CurveView,
  DocumentRefusal,
  DrapeState,
  DrapeUnavailable,
  ExtraPieceView,
  FlyProblem,
  FlyView,
  GuideView,
  SizesView,
  HistoryView,
  InteractionView,
  LinesView,
  Measurement,
  FoldProblem,
  NotPrintable,
  PagesView,
  Paper,
  PatternEdgeKind,
  PatternEdgeView,
  PatternPieceView,
  PatternRefusal,
  PatternTarget,
  PatternView,
  PieceView,
  PiecesView,
  PrintMissing,
  PrintWarning,
  RefLineKey,
  SeamView,
  SelectionView,
  Span,
  UiUpdate,
} from '../generated';
import { CENTRE_BACK, CENTRE_FRONT, CUFF_HEIGHT_MAX_MM, FACING_DEFAULT_MM } from '../generated';
import type { CoreClient } from './client';
import { language } from '../i18n';
import { Store } from './store';

/** Why the fake does not print, as the core says it: the table not looked at, or not done yet. */
const NOT_SHOWN: PrintMissing = { why: { type: 'notShown' }, piece: null, curve: null };
const PREPARING: PrintMissing = { why: { type: 'preparing' }, piece: null, curve: null };

/** The avatar of a new fake core: the largest ease is the one the core reports (`EASE_MAX_MM`). */
function emptyAvatar(): AvatarView {
  return { measurements: [], sizes: [], size: null, form: 1, easeMm: 0, easeMaxMm: 20, easeGainMm: [0, 0, 0], easeReaches: [true, true, true], waistHeld: false, bustHeld: false, fabric: 'tela' };
}

/**
 * In-memory client for tests and for developing the UI without WASM. No geometry: it only
 * echoes what the core would report back for view-state commands (mode, selection, anchors,
 * overlay, pointer gestures) and records every command in `dispatched`.
 */
export class FakeClient implements CoreClient {
  readonly store = new Store();
  readonly dispatched: Command[] = [];
  private revision = 0;
  private gesture = 0;
  /** The identity the next step of the history gets, as the core's (`HistoryView.step`). */
  private nextStep = 1;
  private interaction: InteractionView = {
    mode: 'body',
    selection: null,
    hover: 'none',
    hoverMoves: false,
    snap: null,
    gestureActive: false,
    referenceUnderPointer: null,
    pullingCloth: false,
  };
  private anchors: AnchorsView = { enabled: false, points: [] };

  /**
   * How `setWorn { on: true }` goes on: `'manual'` (the default, for tests) stays on "preparing"
   * until `advanceDrape()`; with times in ms it goes preparing -> falling -> still by itself.
   */
  drapeTiming: 'manual' | { preparingMs: number; fallingMs: number } = 'manual';
  /** When set, `setWorn { on: true }` answers `unavailable` with this reason, as on a weak device. */
  wornUnavailable: DrapeUnavailable | null = null;
  private drapeTimer: ReturnType<typeof setTimeout> | null = null;

  constructor() {
    this.push({
      history: { canUndo: false, canRedo: false, undoLabel: null, redoLabel: null, step: 0, loaded: 0 },
      avatar: emptyAvatar(),
      lines: { curves: [], symmetry: false },
      pieces: { pieces: [] },
      pattern: { revision: 0, tableMm: [0, 0], pieces: [], seams: [], pages: null, fabric: null, sewing: [], closedAround: false },
      interaction: this.interaction,
      anchors: this.anchors,
      drape: { state: { type: 'off' } },
      guide: { traced: [], closedZones: 0, pieces: 0, printable: false, missing: NOT_SHOWN, hemDropped: false, centreSeams: 0, snug: null },
      sizes: { running: false, checks: [] },
      sketch: { state: 'idle', attempt: 0, problems: [], feedback: '', reason: null, shown: false, discardable: false, previewGesture: null },
      perf: { enabled: false, frameCpuMs: 0, passes: [] },
      system: {
        adapterName: 'fake',
        backend: 'fake',
        timestampQuery: false,
        gpuStatus: 'ok',
        maxTextureDimension2d: 8192,
      },
    });
  }

  /** Test helper: delivers an update as the core would, with the next revision. */
  push(update: Partial<Omit<UiUpdate, 'revision'>>): void {
    this.store.apply({ revision: ++this.revision, events: [], ...update });
  }

  /** The state of the garment on the body, as last reported. */
  private drapeState(): DrapeState {
    return this.getState()?.drape.state ?? { type: 'off' };
  }

  private setDrape(state: DrapeState): void {
    this.push({ drape: { state } });
  }

  private stopDrapeTimer(): void {
    if (this.drapeTimer !== null) clearTimeout(this.drapeTimer);
    this.drapeTimer = null;
  }

  /** With `drapeTiming` in ms, takes the next step after its time. */
  private scheduleDrape(): void {
    this.stopDrapeTimer();
    const timing = this.drapeTiming;
    if (timing === 'manual') return;
    const kind = this.drapeState().type;
    if (kind !== 'preparing' && kind !== 'falling') return;
    this.drapeTimer = setTimeout(
      () => {
        this.drapeTimer = null;
        this.advanceDrape();
      },
      kind === 'preparing' ? timing.preparingMs : timing.fallingMs,
    );
  }

  /** Test helper: the garment takes its next step, preparing -> falling -> still. Elsewhere nothing. */
  advanceDrape(): void {
    const kind = this.drapeState().type;
    if (kind === 'preparing') this.setDrape({ type: 'falling' });
    else if (kind === 'falling') this.setDrape({ type: 'still' });
    else return;
    this.scheduleDrape();
  }

  /** Test helper: the device is lost or found short while the garment is worn: it goes off with a reason (D74). */
  loseDrape(reason: DrapeUnavailable): void {
    this.stopDrapeTimer();
    this.setDrape({ type: 'unavailable', reason });
  }

  /** Test helper: the pointer hovers over a reference line in the lines mode, as the core reports it (the chip "Ricalca"). */
  hoverReference(line: RefLineKey | null): void {
    this.setInteraction({ referenceUnderPointer: line });
  }

  /** The references traced so far: tracing one again overlaps its line. */
  private readonly traced = new Set<RefLineKey>();

  /**
   * `traceReference` as the core does it, in small (M3-T33): one more smooth line, closed for a
   * ring (open with the mirror on for a ring across the centre, half as long), selected, one undo
   * step `drawLine`. The centre front or back with the mirror on, or a reference traced already,
   * is refused with `overlapsLine`. What is on the right with the mirror on is
   * its twin on the left. Lengths are rough.
   */
  private traceReference(asked: RefLineKey): void {
    const lines = this.getState()?.lines ?? { curves: [], symmetry: false };
    const mirror = lines.symmetry;
    const twins: Partial<Record<RefLineKey, RefLineKey>> = { armholeR: 'armholeL', sideR: 'sideL', shoulderLineR: 'shoulderLineL', elbowR: 'elbowL', wristR: 'wristL', kneeR: 'kneeL', ankleR: 'ankleL' };
    const line = mirror ? (twins[asked] ?? asked) : asked;
    if ((mirror && (line === 'centerFront' || line === 'centerBack')) || this.traced.has(line)) {
      this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason: 'overlapsLine', detail: '' }] });
      return;
    }
    this.traced.add(line);
    const lengths: Partial<Record<RefLineKey, number>> = { bust: 900, underbust: 780, waist: 700, hips: 960, neckBase: 380, armholeL: 420, armholeR: 420, elbowL: 230, elbowR: 230, wristL: 150, wristR: 150, kneeL: 360, kneeR: 360, ankleL: 200, ankleR: 200 };
    const ring = line in lengths;
    const across = ring && !/^(armhole|elbow|wrist|knee|ankle)/.test(line);
    const closed = ring && !(mirror && across);
    const lengthMm = (lengths[line] ?? 400) / (mirror && across ? 2 : 1);
    const nodeCount = Math.max(Math.round(lengthMm / 60), closed ? 10 : 2);
    const id = Math.max(-1, ...lines.curves.map((c) => c.id)) + 1;
    this.push({
      lines: { ...lines, curves: [...lines.curves, { id, kind: 'spline', nodeCount, closed, lengthMm, stale: false, problem: null, dropMm: 0, fanDeg: null, innerCutMm: null }] },
    });
    this.setHistory({ canUndo: true, undoLabel: { type: 'drawLine' }, canRedo: false, redoLabel: null });
    this.setInteraction({ selection: { type: 'curve', id, kind: 'spline' }, referenceUnderPointer: null });
    this.setGuide({ traced: this.tracedFacts(mirror) });
  }

  /** `guide.traced` as the core says it: what Ricalca refuses, in the order of `RefLineKey`; with the mirror on the middle line and the twins on the right too. */
  private tracedFacts(mirror: boolean): RefLineKey[] {
    const order: RefLineKey[] = ['centerFront', 'centerBack', 'bust', 'underbust', 'waist', 'hips', 'sideL', 'sideR', 'shoulderLineL', 'shoulderLineR', 'neckBase', 'armholeL', 'armholeR', 'elbowL', 'elbowR', 'wristL', 'wristR', 'kneeL', 'kneeR', 'ankleL', 'ankleR'];
    const twins: Partial<Record<RefLineKey, RefLineKey>> = { armholeR: 'armholeL', sideR: 'sideL', shoulderLineR: 'shoulderLineL', elbowR: 'elbowL', wristR: 'wristL', kneeR: 'kneeL', ankleR: 'ankleL' };
    return order.filter((k) => this.traced.has(k) || (mirror && (k === 'centerFront' || k === 'centerBack' || this.traced.has(twins[k] ?? k))));
  }

  /** Test helper: the core selects something (a tap on a line or a node). */
  select(selection: SelectionView | null): void {
    this.setInteraction({ selection });
  }

  /** Test helper: the pieces as the core will report them (any status). */
  setPieces(pieces: PieceView[]): void {
    const view: PiecesView = { pieces };
    this.push({ pieces: view });
  }

  /**
   * Test helper: the pattern table as the core will report it, with its geometry buffer. Like
   * the core, a new `revision` (one more than the current) goes with every new buffer.
   */
  setPattern(pattern: Omit<PatternView, 'revision'>, geometry: Float32Array): void {
    this.patternGeometry = geometry;
    this.bareMm = pattern.tableMm;
    const revision = (this.getState()?.pattern.revision ?? 0) + 1;
    this.push({ pattern: { ...pattern, revision } });
  }

  /**
   * Test helper: the sample garment of {@link sampleTable}, two pieces of a skirt laid out on the
   * table, with its lines and pieces sections.
   */
  showSampleTable(): void {
    const sample = sampleTable();
    this.setLines(sample.lines);
    this.setPieces(sample.pieces);
    this.setPattern(sample.pattern, sample.geometry);
  }

  /**
   * Test helper: {@link sampleTable} with the mirror on (M3-T11, M3-T16): the centre front of
   * "Davanti" and the centre back of "Dietro" are the centres of the body, the edges whose kind
   * `setEdgeCentre` sets (Piega / Cucitura / Aperto, {@link centreKind}); "Davanti" on the fold
   * with its other half (`unfolded`), "Dietro" sewn to its mirrored copy at the centre back,
   * and a waistband, "Cinturino", from the centre front on the fold to the centre back left
   * open. The table follows `setEdgeCentre` as the core does: the kind of the edges, no margin
   * on the fold, the other half only on the fold, the seam of a piece with its copy, `cut`.
   */
  showMirroredSampleTable(): void {
    this.showMirrored(sampleTable(true), [
      [`1/${CENTRE_BACK}`, 'seam'],
      [`2/${CENTRE_BACK}`, 'open'],
    ]);
  }

  /** Test helper: a sample with the mirror on; `centres` are the edges on a centre that are not on the fold. */
  showMirrored(sample: ReturnType<typeof sampleTable>, centres: readonly (readonly [string, CentreKind])[]): void {
    this.centres.clear();
    for (const [edge, kind] of centres) this.centres.set(edge, kind);
    this.unfolded.clear();
    for (const piece of sample.pattern.pieces) this.unfolded.set(piece.id, piece.unfolded);
    this.setLines(sample.lines);
    this.setPieces(sample.pieces);
    this.setPattern(sample.pattern, sample.geometry);
  }

  /**
   * Test helper: a piece of the table that cannot lie on the fold, as the core says it (`refused`,
   * and the print blocked): no other half, the edges of the centre as they were.
   */
  refuseFold(piece: number, why: FoldProblem): void {
    this.editTable((view) =>
      view.id === piece ? { ...view, refused: { type: 'notOnFold', why }, unfolded: { offset: 0, count: 0 } } : view,
    );
  }

  /** Test helper: the document has lines on the right half, so that turning the mirror on is refused (`rightSide`). */
  linesOnRight = false;

  /** The other half of each piece of the mirrored sample, as it is on the fold. */
  private readonly unfolded = new Map<number, Span>();

  /** The settings of the centre edges, by `piece/curve`, as `setEdgeCentre` left them. */
  private readonly centres = new Map<string, CentreKind>();

  /**
   * The spread ratio of the edges, by `piece/curve`, as `setEdgeSpread` left them (1, the
   * default, is no setting), and the edges `setEdgeGathered` turned on. The table shows them
   * as the views of the core do (`showOpening`): the length of the stretches, the ratio, the
   * turn of a hem, the gathering, the lengths sewn of the seams, and a refusal above ×3; the
   * geometry buffer is not opened (the fake draws no flare, only says it).
   */
  private readonly spreads = new Map<string, number>();
  private readonly gathered = new Set<string>();

  /** The spread ratio of an edge, as the core keeps it: its setting or 1. */
  spreadRatio(piece: number, curve: number): number {
    return this.spreads.get(`${piece}/${curve}`) ?? 1;
  }

  /** Whether an edge is gathered ("Arriccia"), as the core keeps it. */
  isGathered(piece: number, curve: number): boolean {
    return this.gathered.has(`${piece}/${curve}`);
  }

  /**
   * The kind of a centre edge as the core decides it (D49): its setting, or the fold, but the
   * centre back of a piece that touches both centres is a seam.
   */
  centreKind(piece: number, curve: number, touchesBoth = false): CentreKind {
    return this.centres.get(`${piece}/${curve}`) ?? (touchesBoth && curve === CENTRE_BACK ? 'seam' : 'fold');
  }

  /** Test helper: the curves as the core will report them (for example with a `problem`). */
  setLines(lines: LinesView): void {
    this.push({ lines });
  }

  /**
   * Test helper: the undo and redo buttons as the core would report them. A new undo step (an
   * `undoLabel` given and nothing to redo) gets a new `step`, as in the core, and a
   * `loadDocument` makes it the `loaded` one; `step` and `loaded` given win.
   */
  setHistory(history: Partial<HistoryView>): void {
    const current = this.getState()?.history ?? { canUndo: false, canRedo: false, undoLabel: null, redoLabel: null, step: 0, loaded: 0 };
    const next = { ...current, ...history };
    if (history.step === undefined && history.undoLabel != null && !next.canRedo) {
      next.step = this.nextStep++;
      if (history.loaded === undefined && history.undoLabel.type === 'loadDocument') next.loaded = next.step;
    }
    this.push({ history: next });
  }

  /** Test helper: the avatar as the core will report it (a size table, a measurement not reached). */
  setAvatar(avatar: Partial<AvatarView>): void {
    const current = this.getState()?.avatar ?? emptyAvatar();
    this.push({ avatar: { ...current, ...avatar } });
  }

  /** The measurement whose ring is lit on the body, as the last `highlightMeasurement` set it. */
  highlighted: Measurement | null = null;

  /** The reference lit on the body for the guide, as the last `highlightReference` set it. */
  highlightedReference: RefLineKey | null = null;

  /** Test helper: the facts of the guide as the core will report them (a zone closed, a piece, printable). */
  setGuide(guide: Partial<GuideView>): void {
    const current = this.getState()?.guide ?? { traced: [], closedZones: 0, pieces: 0, printable: false, missing: NOT_SHOWN, hemDropped: false, centreSeams: 0, snug: null };
    const next = { ...current, ...guide };
    // As the core: `missing` is null exactly when printable; a cause is kept until another is given.
    if (guide.missing === undefined) next.missing = next.printable ? null : (current.missing ?? PREPARING);
    if (!next.printable) next.snug = null;
    this.push({ guide: next });
  }

  /** Test helper: the check at the nine sizes as the core will report it (some sizes with a warning, still running). */
  setSizes(sizes: Partial<SizesView>): void {
    const current = this.getState()?.sizes ?? { running: false, checks: [] };
    this.push({ sizes: { ...current, ...sizes } });
  }

  dispatch(cmd: Command): void {
    this.dispatched.push(cmd);
    switch (cmd.type) {
      case 'highlightMeasurement':
        this.highlighted = cmd.key;
        break;
      case 'highlightReference':
        // View state only: nothing is sent back.
        this.highlightedReference = cmd.line;
        break;
      case 'applySize':
        this.setAvatar({ size: cmd.size });
        break;
      case 'setMode': {
        // Like the core: a mode change clears selection, hover, snap and the print preview.
        const pattern = this.getState()?.pattern;
        if (cmd.mode !== this.interaction.mode && pattern?.pages != null) {
          this.printPreview = null;
          this.push({ pattern: { ...pattern, revision: pattern.revision + 1, pages: null } });
        }
        this.setInteraction({ mode: cmd.mode, selection: null, hover: 'none', snap: null });
        break;
      }
      case 'deleteSelection': {
        const sel = this.interaction.selection;
        if (sel?.type === 'piece') {
          const pieces = this.getState()?.pieces.pieces ?? [];
          this.setPieces(pieces.filter((p) => p.id !== sel.id));
        }
        this.setInteraction({ selection: null });
        break;
      }
      case 'edit':
        if (cmd.edit.type === 'setForm') {
          // Like the core: the form is in [0, 1].
          const { amount } = cmd.edit;
          if (amount >= 0 && amount <= 1) this.setAvatar({ form: amount });
          else this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason: 'outOfRange', detail: '' }] });
        } else if (cmd.edit.type === 'setEase') {
          // Like the core: the ease is in [0, easeMaxMm] mm. No geometry here: the gains stay at 0.
          const { mm } = cmd.edit;
          const max = this.getState()?.avatar.easeMaxMm ?? emptyAvatar().easeMaxMm;
          if (mm >= 0 && mm <= max) this.setAvatar({ easeMm: mm });
          else this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason: 'outOfRange', detail: '' }] });
        } else if (cmd.edit.type === 'setFabric') {
          // Like the core: the fabric of the document, Tela by default (D72).
          this.setAvatar({ fabric: cmd.edit.fabric });
        } else if (cmd.edit.type === 'setPieceName') {
          const { id, name } = cmd.edit;
          const pieces = this.getState()?.pieces.pieces ?? [];
          if (name.length > 40 || name.includes('\n')) {
            this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason: 'invalidName', detail: '' }] });
          } else {
            this.setPieces(pieces.map((p) => (p.id === id ? { ...p, name } : p)));
          }
        } else if (cmd.edit.type === 'setPieceCopies') {
          const { id, copies } = cmd.edit;
          const pieces = this.getState()?.pieces.pieces ?? [];
          this.setPieces(pieces.map((p) => (p.id === id ? { ...p, copies } : p)));
          this.editTable((view) => (view.id === id ? { ...view, copies } : view));
        } else if (cmd.edit.type === 'setEdgeAllowance') {
          this.setAllowance(cmd.edit.edge.piece, cmd.edit.edge.curve, cmd.edit.mm);
        } else if (cmd.edit.type === 'setCurveDrop') {
          this.setDrop(cmd.edit.curve, cmd.edit.mm);
        } else if (cmd.edit.type === 'setSymmetry') {
          // Like the core: a switch of the lines, one undo step; the settings of the centres stay.
          const lines = this.getState()?.lines ?? { curves: [], symmetry: false };
          if (cmd.edit.on && !lines.symmetry && this.linesOnRight) {
            // Like the core: turning the mirror on with lines on the right half is refused.
            this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason: 'rightSide', detail: '' }] });
          } else if (lines.symmetry !== cmd.edit.on) {
            this.setLines({ ...lines, symmetry: cmd.edit.on, ...(!cmd.edit.on && this.linesOnRight ? { rightHalf: true } : { rightHalf: undefined }) });
            this.setHistory({ canUndo: true, undoLabel: { type: 'setSymmetry' }, canRedo: false, redoLabel: null });
          }
        } else if (cmd.edit.type === 'setEdgeCentre') {
          this.setCentre(cmd.edit.edge.piece, cmd.edit.edge.curve, cmd.edit.kind);
        } else if (cmd.edit.type === 'setEdgeSpread') {
          this.setSpread(cmd.edit.edge.piece, cmd.edit.edge.curve, cmd.edit.ratio);
        } else if (cmd.edit.type === 'setEdgeGathered') {
          this.setGathered(cmd.edit.edge.piece, cmd.edit.edge.curve, cmd.edit.on);
        } else if (cmd.edit.type === 'setBand') {
          this.setBand(cmd.edit.curve, cmd.edit.mm);
        } else if (cmd.edit.type === 'setFacing') {
          this.setFacing(cmd.edit.curve, cmd.edit.mm);
        }
        break;
      case 'patternPointer': {
        // Like the core, without the values (a drag of the margin or the hem needs the
        // geometry): a `down` on a margin or an edge selects it, a tap on a piece selects the
        // piece, a tap between the pieces deselects.
        const { phase, target } = cmd;
        if (phase === 'down') {
          const selection: SelectionView | undefined =
            target.type === 'margin' || target.type === 'edge'
              ? { type: 'edge', piece: target.piece, curve: target.curve }
              : target.type === 'spread'
                ? { type: 'edge', piece: target.edge.piece, curve: target.edge.curve }
                : undefined;
          this.tableDrag = this.startTableDrag(cmd.gesture, cmd.atMm, target);
          this.setInteraction(selection ? { selection, gestureActive: true } : { gestureActive: true });
        } else if (phase === 'move' || (phase === 'up' && this.tableDrag !== null)) {
          this.moveTableDrag(cmd.gesture, cmd.atMm);
          if (phase === 'up') {
            this.tableDrag = null;
            this.setInteraction({ gestureActive: false });
          }
        } else if (phase === 'up') {
          if (target.type === 'piece') this.setInteraction({ selection: { type: 'piece', id: target.piece }, gestureActive: false });
          else if (target.type === 'none') this.setInteraction({ selection: null, gestureActive: false });
          else this.setInteraction({ gestureActive: false });
        } else if (phase === 'cancel') {
          const open = this.tableDrag;
          this.tableDrag = null;
          if (open?.kind === 'margin') this.setAllowance(open.piece, open.curve, open.from);
          else if (open?.kind === 'hem') this.setDrop(open.curve, open.from);
          else if (open?.kind === 'spread') this.setSpread(open.piece, open.curve, open.from);
          this.setInteraction({ gestureActive: false });
        }
        break;
      }
      case 'selectPiece':
        // Like the core: an unknown piece is rejected, a known one selected.
        if ((this.getState()?.pieces.pieces ?? []).some((p) => p.id === cmd.id)) {
          this.setInteraction({ selection: { type: 'piece', id: cmd.id } });
        } else {
          this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason: 'unknownId', detail: '' }] });
        }
        break;
      case 'selectCurve':
        {
          const curve = (this.getState()?.lines.curves ?? []).find((c) => c.id === cmd.id);
          if (curve) {
            this.setInteraction({ selection: { type: 'curve', id: cmd.id, kind: curve.kind } });
            break;
          }
        }
        {
          this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason: 'unknownId', detail: '' }] });
        }
        break;
      case 'deselect':
        this.setInteraction({ selection: null });
        break;
      case 'previewPrint': {
        // Like the core: only in the pattern mode; the sheets of the table as it is.
        const pattern = this.getState()?.pattern;
        if (this.interaction.mode !== 'pattern' || !pattern) break;
        this.printPreview = cmd.paper;
        const pages = cmd.paper === null ? null : samplePages(pattern, this.patternGeometry, cmd.paper);
        this.push({ pattern: { ...pattern, revision: pattern.revision + 1, pages } });
        break;
      }
      case 'exportPdf': {
        // Like the core, without a real layout: a small PDF, one page per sheet of the
        // preview and a cover, or the reason it cannot be printed.
        const pattern = this.getState()?.pattern;
        const pages = pattern ? samplePages(pattern, this.patternGeometry, cmd.paper) : null;
        const blocked: NotPrintable | null = pages === null ? { type: 'noPieces' } : pages.blocked;
        if (cmd.title !== null && (cmd.title.length > 40 || /[\u0000-\u001f]/.test(cmd.title))) {
          this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason: 'invalidName', detail: '' }] });
        } else if (blocked !== null || pages === null) {
          this.exported = new Uint8Array(0);
          this.store.apply({
            revision: ++this.revision,
            events: [{ type: 'commandRejected', reason: 'notPrintable', detail: '', print: blocked ?? { type: 'noPieces' } }],
          });
        } else {
          const count = pages.sheets.length + 1;
          this.exported = fakePdf(cmd.title?.trim() || 'Cartamodello', count);
          const size = this.getState()?.avatar.size ?? null;
          this.store.apply({
            revision: ++this.revision,
            events: [{ type: 'exportReady', bytes: this.exported.length, pages: count, paper: cmd.paper, size, warnings: pages.warnings }],
          });
        }
        break;
      }
      case 'saveDocument': {
        // Like the core: the envelope of D47 around the document, handed over once.
        this.saved = `${JSON.stringify({ format: FILE_FORMAT, schema: 1, body: FAKE_BODY, document: this.document }, null, 2)}\n`;
        const bytes = new TextEncoder().encode(this.saved).length;
        this.store.apply({ revision: ++this.revision, events: [{ type: 'documentReady', bytes }] });
        break;
      }
      case 'loadDocument':
      case 'openExample': {
        // Like the core, without the geometry: the checks of the envelope, a document kept as
        // it is (no state follows from it), one undo step.
        const read = readProject(cmd.json);
        if ('refusal' in read) {
          this.store.apply({
            revision: ++this.revision,
            events: [{ type: 'commandRejected', reason: 'invalidDocument', detail: '', document: read.refusal }],
          });
        } else {
          this.document = read.document;
          this.setHistory({ canUndo: true, undoLabel: { type: 'loadDocument' }, canRedo: false, redoLabel: null });
        }
        break;
      }
      case 'hoverEnd':
        this.setInteraction({ hover: 'none', snap: null });
        break;
      case 'pointer':
        if (cmd.phase === 'down') this.setInteraction({ gestureActive: true });
        else if (cmd.phase === 'up' || cmd.phase === 'cancel') this.setInteraction({ gestureActive: false });
        break;
      case 'setAnchors':
        this.anchors = { ...this.anchors, enabled: cmd.enabled };
        this.push({ anchors: this.anchors });
        break;
      case 'setWorn':
        this.stopDrapeTimer();
        if (!cmd.on) {
          if (this.drapeState().type !== 'off') this.setDrape({ type: 'off' });
        } else if (this.wornUnavailable !== null) {
          this.setDrape({ type: 'unavailable', reason: this.wornUnavailable });
        } else {
          this.setDrape({ type: 'preparing' });
          this.scheduleDrape();
        }
        break;
      case 'redrape': {
        const kind = this.drapeState().type;
        const state = this.drapeState();
        if (kind === 'preparing' || kind === 'falling' || kind === 'still' || (state.type === 'unavailable' && (state.reason === 'unstable' || state.reason === 'fellOff'))) {
          this.setDrape({ type: 'preparing' });
          this.scheduleDrape();
        }
        break;
      }
      case 'setPerfOverlay':
        this.push({ perf: { enabled: cmd.enabled, frameCpuMs: 0, passes: [] } });
        break;
      case 'setButtons':
        this.setButtons(cmd.curve, cmd.mm);
        break;
      case 'setCollar':
        this.setCollar(cmd.curve, cmd.on);
        break;
      case 'setBias':
        this.setCollar(cmd.curve, false);
        this.setHistory({ canUndo: true, undoLabel: { type: 'setBias' }, canRedo: false, redoLabel: null });
        break;
      case 'setFrontZip':
        // Like the core, without the zip on the table: the front opens, and the collar can go.
        if (this.collarOffer?.curve === cmd.curve && this.collarOffer.zipMm !== null) this.offerCollar(cmd.curve);
        break;
      case 'setCuff':
        this.setCuff(cmd.curve, cmd.mm);
        break;
      case 'setPocket':
        this.setPocket(cmd.curve, cmd.on);
        break;
      case 'setZip':
        // Like the core with `ZIP_MAKES_FLY`: where a fly is offered the zip comes with it.
        if (cmd.on !== (this.zipKind(cmd.curve) !== null)) this.setZip(cmd.curve, cmd.on ? (this.flyOffered ? 'fly' : 'zip') : null);
        break;
      case 'setFly':
        if (cmd.on !== (this.zipKind(cmd.curve) === 'fly')) this.setZip(cmd.curve, cmd.on ? 'fly' : 'zip');
        break;
      case 'traceReference':
        this.traceReference(cmd.line);
        break;
      default:
        break;
    }
  }

  /** Like the core for the document only: the waistband of a line is there or not (the fake cuts no band). */
  private setBand(curve: number, mm: number | null): void {
    const pattern = this.getState()?.pattern;
    if (pattern === undefined) return;
    const rest = (pattern.bands ?? []).filter((b) => b.curve !== curve);
    const band = { curve, heightMm: mm ?? 0, problem: null, label: pattern.seams.length, ringMm: 700, overlapMm: 0, betterShaped: false };
    // The indices of `bandEdges` are those of the bands of `setPattern`: with one band taken, none is left.
    this.push({ pattern: { ...pattern, bands: mm === null ? rest : [...rest, band], bandEdges: mm === null ? [] : pattern.bandEdges } });
  }

  /**
   * Like the core without its geometry: the facing of a line, its letter on every edge of the line, and one
   * piece on the table, a plain strip 300 mm long below the others.
   */
  private setFacing(curve: number, mm: number | null): void {
    const pattern = this.getState()?.pattern;
    if (pattern === undefined) return;
    const curves = (pattern.facings ?? []).map((f) => f.curve).filter((c) => c !== curve);
    if (mm !== null) curves.push(curve);
    const label = pattern.seams.length;
    const facings = curves.map((c, i) => ({ curve: c, widthMm: mm ?? FACING_DEFAULT_MM, problem: null, label: label + i, at: null, ringMm: 700, turned: false }));
    const facingEdges = pattern.pieces.flatMap((p) =>
      p.edges.flatMap((e, edge) => {
        const band = curves.indexOf(e.curve);
        return band < 0 ? [] : [{ band, piece: p.id, edge }];
      }),
    );
    const bare = (pattern.extras ?? []).filter((x) => x.kind !== 'facing');
    const coords = [...this.patternGeometry];
    const span = (points: readonly (readonly [number, number])[]): Span => {
      const offset = coords.length / 2;
      for (const [x, y] of points) coords.push(x, y);
      return { offset, count: points.length };
    };
    const strips = facings.map((f, band) => {
      const w = f.widthMm;
      return {
        kind: 'facing' as const,
        band,
        part: 0,
        parts: 1,
        name: 'Paramontura vita – Davanti',
        label: f.label,
        atMm: [30, pattern.tableMm[1] + 20 + band * (w + 30)] as [number, number],
        lenMm: 300,
        heightMm: w,
        outline: span([[0, 0], [0, w], [300, w], [300, 0], [0, 0]]),
        cutLine: span([[-10, -10], [-10, w], [310, w], [310, -10], [-10, -10]]),
        fold: span([]),
        grain: span([[150, w - 10], [150, 10]]),
        notches: span([]),
        letterMm: [150, 0] as [number, number],
      };
    });
    this.patternGeometry = new Float32Array(coords);
    const extras = [...strips, ...bare];
    this.push({ pattern: { ...pattern, revision: pattern.revision + 1, tableMm: this.roomFor(extras), facings, facingEdges, extras } });
    this.setInteraction({});
  }

  /** The table as `setPattern` gave it, and how large it is with the added pieces below. */
  private bareMm: [number, number] = [0, 0];
  private roomFor(extras: readonly ExtraPieceView[]): [number, number] {
    const g = this.patternGeometry;
    const bottom = (x: ExtraPieceView) => Math.max(...Array.from({ length: x.cutLine.count }, (_, i) => x.atMm[1] + (g[2 * (x.cutLine.offset + i) + 1] ?? 0)));
    return [this.bareMm[0], Math.max(this.bareMm[1], ...extras.map((x) => bottom(x) + 15))];
  }

  private collarOffer: { curve: number; addsButtons: boolean; problem: CollarProblem | null; zipMm: number | null } | null = null;
  private cuffOffer: { curve: number; opensMm: number | null; opensSeam: number | null; problem: CuffProblem | null; mostMm: number | null } | null = null;

  /** Test helper: the core offers a collar on the neckline `curve`, and says what a tap would do. */
  offerCollar(curve: number, offer: { addsButtons?: boolean; problem?: CollarProblem | null; zipMm?: number | null } = {}): void {
    this.collarOffer = { curve, addsButtons: false, problem: null, zipMm: null, ...offer };
    const pattern = this.getState()?.pattern;
    if (pattern !== undefined) this.push({ pattern: { ...pattern, collarable: [curve] } });
    this.setInteraction({});
  }

  /** Test helper: the core offers a cuff on the end of the sleeve `curve`: one that opens, that does not hold, or no higher than `mostMm` (`null`: no room at all). */
  offerCuff(curve: number, offer: { opensMm?: number; opensSeam?: number; problem?: CuffProblem; mostMm?: number | null } = {}): void {
    this.cuffOffer = { curve, opensMm: null, opensSeam: null, problem: null, mostMm: CUFF_HEIGHT_MAX_MM, ...offer };
    const pattern = this.getState()?.pattern;
    if (pattern !== undefined) this.push({ pattern: { ...pattern, cuffable: [curve] } });
    this.setInteraction({});
  }

  /** What the core says of the line selected, with a collar or a cuff on offer (`collar`, `cuff`, and `flounce` beside them). */
  private chips(): Partial<InteractionView> {
    if (this.collarOffer === null && this.cuffOffer === null) return {};
    const pattern = this.getState()?.pattern;
    const sel = this.interaction.selection;
    const curve = sel?.type === 'edge' ? sel.curve : sel?.type === 'curve' ? sel.id : null;
    const collared = pattern?.collars?.some((c) => c.curve === curve) ?? false;
    const offer = this.collarOffer;
    const cuff = this.cuffOffer;
    const free = pattern?.pieces.some((p) => p.edges.some((e) => e.curve === curve && e.kind === 'free')) ?? false;
    const on = collared ? 'collar' : pattern?.facings?.some((f) => f.curve === curve) ? 'facing' : pattern?.cuffs?.some((c) => c.curve === curve) ? 'cuff' : null;
    return {
      collar: offer === null || offer.curve !== curve || collared ? undefined : { ...offer },
      cuff: cuff === null || cuff.curve !== curve ? undefined : { curve: cuff.curve, mostMm: cuff.mostMm },
      flounce: curve === null || !free ? undefined : { curve, problem: on },
    };
  }

  /** `curve` on every piece, as `bandEdges` with one band. */
  private edgesAlong(curve: number): { band: number; piece: number; edge: number }[] {
    const pieces = this.getState()?.pattern.pieces ?? [];
    return pieces.flatMap((p) => p.edges.flatMap((e, edge) => (e.curve === curve ? [{ band: 0, piece: p.id, edge }] : [])));
  }

  /**
   * Like the core without its geometry: the collar of a neckline and the two pieces of it, half on the fold, below the
   * others; with `addsButtons` the front is buttoned in the same step.
   */
  private setCollar(curve: number, on: boolean): void {
    const offer = this.collarOffer;
    const there = this.getState()?.pattern.collars?.some((c) => c.curve === curve) ?? false;
    if (offer === null || on === there || (on && offer.problem !== null)) return;
    if (on && offer.addsButtons) {
      this.setButtons(CENTRE_FRONT, 12);
      this.collarOffer = { ...offer, addsButtons: false };
    }
    const pattern = this.getState()!.pattern;
    const label = pattern.seams.length + ((pattern.laps ?? []).length > 0 ? 1 : 0);
    const coords = [...this.patternGeometry];
    const span = (points: readonly Point[]): Span => {
      const offset = coords.length / 2;
      for (const [x, y] of points) coords.push(x, y);
      return { offset, count: points.length };
    };
    const top = this.bareMm[1];
    const half = (kind: 'collarStand' | 'collar', name: string, letter: number, y: number, h: number, outline: Point[]): ExtraPieceView => ({
      kind,
      band: 0,
      part: 0,
      parts: 1,
      name,
      label: letter,
      atMm: [45, y],
      lenMm: 200,
      heightMm: h,
      outline: span(outline),
      cutLine: span(cutLine(outline, [0, ...outline.slice(2).map(() => 10)])),
      fold: span(outline.slice(0, 2)),
      grain: span([[12, h - 5], [12, 5]]),
      notches: span([[110, h], [110, h + 5]]),
      letterMm: [100, h],
    });
    const words = language === 'it' ? (['Listino', 'Colletto', 'tagliare 2 sulla piega + 1 in tela adesiva'] as const) : (['Collar stand', 'Collar', 'cut 2 on the fold + 1 in fusible interfacing'] as const);
    const own = on
      ? [
          half('collarStand', `${words[0]}, ${words[2]}`, label, top + 20, 30, [[0, 0], [0, 30], [130, 30], [180, 26], [222, 15], [214, -10], [175, -3], [130, 0], [0, 0]]),
          half('collar', `${words[1]}, ${words[2]}`, label + 1, top + 90, 45, [[0, 0], [0, 45], [130, 45], [170, 49], [205, 62], [220, -5], [130, 0], [0, 0]]),
        ]
      : [];
    const extras = [...(pattern.extras ?? []).filter((x) => x.kind !== 'collarStand' && x.kind !== 'collar'), ...own];
    this.patternGeometry = new Float32Array(coords);
    this.setHistory({ canUndo: true, undoLabel: { type: 'setCollar' }, canRedo: false, redoLabel: null });
    const collars = on ? [{ curve, problem: null, labels: [label, label + 1] as [number, number], sewnMm: 400, lapMm: 15 }] : [];
    this.push({ pattern: { ...pattern, revision: pattern.revision + 1, tableMm: this.roomFor(extras), collars, collarEdges: on ? this.edgesAlong(curve) : [], extras } });
    this.setInteraction({});
  }

  /** Like the core without its geometry: the cuff of the end of a sleeve, as `offerCuff` said it, and its strip, that stands. */
  private setCuff(curve: number, asked: number | null): void {
    const pattern = this.getState()?.pattern;
    if (pattern === undefined || this.cuffOffer === null) return;
    const { opensMm, opensSeam, problem, mostMm } = this.cuffOffer;
    if (asked !== null && mostMm === null) return;
    const mm = asked === null ? null : Math.min(asked, mostMm ?? asked);
    const label = pattern.seams.length + 2;
    const coords = [...this.patternGeometry];
    const span = (points: readonly Point[]): Span => {
      const offset = coords.length / 2;
      for (const [x, y] of points) coords.push(x, y);
      return { offset, count: points.length };
    };
    const len = 200;
    const extras = (pattern.extras ?? []).filter((x) => x.kind !== 'cuff');
    if (mm !== null && problem === null) {
      const w = 2 * mm;
      const outline: Point[] = [[0, 0], [0, len], [w, len], [w, 0], [0, 0]];
      extras.push({
        kind: 'cuff',
        band: 0,
        part: 0,
        parts: 1,
        name: language === 'it' ? 'Polsino, tagliare 2 + 2 in tela adesiva' : 'Cuff, cut 2 + 2 in fusible interfacing',
        label,
        atMm: [420, this.bareMm[1] + 20],
        lenMm: len,
        heightMm: mm,
        outline: span(outline),
        cutLine: span(cutLine(outline, [10, 10, 10, 10])),
        fold: span([[mm, 0], [mm, len]]),
        grain: span([[mm / 2, len - 20], [mm / 2, 20]]),
        notches: span([[w, len / 2], [w + 5, len / 2]]),
        letterMm: [w, len / 2],
      });
    }
    this.patternGeometry = new Float32Array(coords);
    this.setHistory({ canUndo: true, undoLabel: { type: 'setCuff' }, canRedo: false, redoLabel: null });
    const cuffs = mm === null ? [] : [{ curve, heightMm: mm, lenMm: len, opensMm, opensSeam, pair: true, problem, label }];
    this.push({ pattern: { ...pattern, revision: pattern.revision + 1, tableMm: this.roomFor(extras), cuffs, cuffEdges: mm === null ? [] : this.edgesAlong(curve), extras } });
    this.setInteraction({});
  }

  /** Test helper: the core offers a pocket on the side seam `curve`, or says it can no longer be (`null`). */
  offerPocket(curve: number | null): void {
    const on = this.getState()?.pattern.pockets?.some((p) => p.curve === curve) ?? false;
    this.setInteraction(curve === null ? { pocket: undefined } : { pocket: { curve, on, problem: null } });
  }

  /**
   * Like the core without its geometry: the pocket of a side seam, its letter, the stretch from 70 to 260 mm
   * of every edge of the line, and one bag, a plain rectangle below the pieces.
   */
  private setPocket(curve: number, on: boolean): void {
    const pattern = this.getState()?.pattern;
    if (pattern === undefined) return;
    this.setInteraction({ pocket: { curve, on, problem: null } });
    const pockets = on ? [{ curve, problem: null, label: pattern.seams.length, sides: 'both' as const, openMm: 150 }] : [];
    const pocketEdges = on
      ? pattern.pieces.flatMap((p) =>
          p.edges.flatMap((e, edge) =>
            e.curve === curve ? [{ closure: 0, piece: p.id, edge, label: pattern.seams.length, chainMm: [0, e.lenMm] as [number, number], openMm: [70, 260] as [number, number] }] : [],
          ),
        )
      : [];
    const bare = (pattern.extras ?? []).filter((x) => x.kind !== 'pocket');
    const coords = [...this.patternGeometry];
    const span = (points: readonly (readonly [number, number])[]): Span => {
      const offset = coords.length / 2;
      for (const [x, y] of points) coords.push(x, y);
      return { offset, count: points.length };
    };
    const bags = pockets.map((p) => ({
      kind: 'pocket' as const,
      band: 0,
      part: 0,
      parts: 1,
      name: 'Sacco tasca sinistra: tagliare 2, uno specchiato',
      label: p.label,
      atMm: [30, pattern.tableMm[1] + 20] as [number, number],
      lenMm: 190,
      heightMm: 150,
      outline: span([[0, 0], [0, 270], [150, 270], [150, 0]]),
      cutLine: span([[-15, -10], [-15, 280], [160, 280], [160, -10]]),
      fold: span([]),
      grain: span([[75, 250], [75, 20]]),
      notches: span([]),
      letterMm: [0, 135] as [number, number],
    }));
    this.patternGeometry = new Float32Array(coords);
    this.push({ pattern: { ...pattern, revision: pattern.revision + 1, pockets, pocketEdges, extras: [...bare, ...bags] } });
  }

  private flyOffered = false;
  /** Test helper: why the next fly does not hold; `null` for one that does. */
  flyProblem: FlyProblem | null = null;

  /** Test helper: the seam `curve` is selected and takes a zip, with `fly` one covered by a fly. */
  offerZip(curve: number, fly = false): void {
    this.flyOffered = fly;
    this.setInteraction({ closure: this.zipChip(curve) });
  }

  private zipKind(curve: number): ClosureKind | null {
    return this.getState()?.pattern.closures?.find((c) => c.curve === curve)?.kind ?? null;
  }

  private zipChip(curve: number): ClosureChip {
    const kind = this.zipKind(curve);
    const chip: ClosureChip = { curve, on: kind !== null, labelCm: 16, whole: false, askedCm: null, place: 'centreFront', problem: null, note: null, held: null };
    return this.flyOffered ? { ...chip, fly: kind !== 'zip' } : chip;
  }

  /**
   * Like the core without its geometry: a zip of 160 mm from the first point of the edges along `curve`, one
   * step. With its fly, on the first piece: the line of the topstitching, and the facing and the shield, plain
   * shapes below the pieces.
   */
  private setZip(curve: number, kind: ClosureKind | null): void {
    const pattern = this.getState()?.pattern;
    if (pattern === undefined) return;
    const open = 160;
    const edges = pattern.pieces.flatMap((p) => p.edges.flatMap((e, edge) => (e.curve === curve ? [{ piece: p.id, edge, lenMm: e.lenMm, span: e.span }] : [])));
    const coords = [...this.patternGeometry];
    const span = (points: readonly (readonly [number, number])[]): Span => {
      const offset = coords.length / 2;
      for (const [x, y] of points) coords.push(x, y);
      return { offset, count: points.length };
    };
    const label = pattern.seams.length;
    const closures: ClosureView[] =
      kind === null
        ? []
        : [{ curve, from: 'start', kind, askedMm: open, problem: null, note: null, place: 'centreFront', level: null, seamMm: edges[0]?.lenMm ?? 0, spanMm: [0, open], reaches: [true, false], group: 0, labelCm: open / 10 }];
    const on = kind === null ? [] : edges;
    const origin = (offset: number): [number, number] => [coords[2 * offset] ?? 0, coords[2 * offset + 1] ?? 0];
    const front = kind === 'fly' ? edges[0] : undefined;
    const holds = front !== undefined && this.flyProblem === null;
    const [x, y] = front === undefined ? [0, 0] : origin(front.span.offset);
    // Down 30 mm inside the centre, round, back to it 10 mm below the zip.
    const round = Array.from({ length: 9 }, (_, i): [number, number] => {
      const a = (i / 8) * (Math.PI / 2);
      return [x + 30 * Math.cos(a), y + open - 20 + 30 * Math.sin(a)];
    });
    const flies: FlyView[] = front === undefined ? [] : [{ closure: 0, piece: front.piece, stitch: holds ? span([[x + 30, y + 2], ...round]) : { offset: 0, count: 0 }, problem: this.flyProblem, label }];
    const rows = 250;
    const bottom = pattern.tableMm[1] - ((pattern.extras ?? []).some((e) => e.kind === 'flyFacing') ? rows : 0);
    const top = bottom + 25;
    const own = { band: 0, part: 0, parts: 1, label, notches: { offset: 0, count: 0 } };
    const pieces: ExtraPieceView[] = holds
      ? [
          {
            ...own,
            kind: 'flyFacing',
            name: 'Finta della patta: tagliare 1 + tela adesiva',
            atMm: [30, top],
            lenMm: 185,
            heightMm: 40,
            outline: span([[0, 0], [0, 185], [12, 183], [28, 173], [38, 160], [40, 150], [40, 0], [0, 0]]),
            cutLine: span([[-15, -10], [-15, 200], [0, 200], [12, 183], [28, 173], [38, 160], [40, 150], [40, -10], [-15, -10]]),
            fold: span([]),
            grain: span([[20, 150], [20, 20]]),
            letterMm: [0, 80],
          },
          {
            ...own,
            kind: 'flyShield',
            name: 'Controfinta: tagliare 1',
            atMm: [130, top],
            lenMm: 195,
            heightMm: 40,
            outline: span([[0, 0], [0, 195], [80, 195], [80, 0], [0, 0]]),
            cutLine: span([[-10, -10], [-10, 205], [90, 205], [90, -10], [-10, -10]]),
            fold: span([[40, 0], [40, 195]]),
            grain: span([[20, 175], [20, 20]]),
            letterMm: [80, 97],
          },
        ]
      : [];
    const extras = [...(pattern.extras ?? []).filter((e) => e.kind !== 'flyFacing' && e.kind !== 'flyShield'), ...pieces];
    this.patternGeometry = new Float32Array(coords);
    this.setHistory({ canUndo: true, undoLabel: { type: 'setClosure' }, canRedo: false, redoLabel: null });
    this.push({
      pattern: {
        ...pattern,
        revision: pattern.revision + 1,
        tableMm: [pattern.tableMm[0], bottom + (holds ? rows : 0)],
        closures,
        closureEdges: on.map((e) => ({ closure: 0, piece: e.piece, edge: e.edge, label: 0, chainMm: [0, e.lenMm], openMm: [0, open] })),
        closureMarks: on.map((e) => ({ closure: 0, piece: e.piece, edge: e.edge, end: 'to', stop: true, slider: true, atMm: [origin(e.span.offset)[0], origin(e.span.offset)[1] + open], along: [0, 1] })),
        flies,
        extras,
      },
    });
    this.setInteraction({ closure: this.zipChip(curve) });
  }

  /**
   * Like the core without its geometry: every piece along the centre `curve` is buttoned, one step; `null` takes
   * the buttons away. The strip is 15 mm to the left of the ends of the edge, with two buttons.
   */
  private setButtons(curve: number, mm: number | null): void {
    const before = this.getState()?.pattern;
    if (before === undefined) return;
    const along = before.pieces.filter((p) => p.edges.some((e) => e.centre === curve));
    for (const p of along) {
      const key = `${p.id}/${curve}`;
      if (mm === null) this.centres.delete(key);
      else this.centres.set(key, { buttons: { mm } });
    }
    const coords = [...this.patternGeometry];
    const span = (points: readonly (readonly [number, number])[]): Span => {
      const offset = coords.length / 2;
      for (const [x, y] of points) coords.push(x, y);
      return { offset, count: points.length };
    };
    const laps = (mm === null ? [] : along).map((p) => {
      const edge = p.edges.findIndex((e) => e.centre === curve);
      const { offset, count } = p.edges[edge]!.span;
      const at = (i: number): [number, number] => [this.patternGeometry[2 * i] ?? 0, this.patternGeometry[2 * i + 1] ?? 0];
      const [[ax, ay], [bx, by]] = [at(offset), at(offset + count - 1)];
      const on = (t: number): [number, number] => [ax + (bx - ax) * t, ay + (by - ay) * t];
      return {
        piece: p.id,
        edge,
        lapMm: 15,
        buttonMm: mm ?? 0,
        strip: span([[ax, ay], [bx, by], [bx - 15, by], [ax - 15, ay]]),
        holes: span([0.25, 0.75].flatMap((t) => [on(t), [on(t)[0] - 12, on(t)[1]] as [number, number]])),
        buttons: span([on(0.25), on(0.75)]),
        problem: null,
        label: before.seams.length,
      };
    });
    this.patternGeometry = new Float32Array(coords);
    this.setHistory({ canUndo: true, undoLabel: { type: 'setCentre' }, canRedo: false, redoLabel: null });
    this.push({ pattern: { ...before, revision: before.revision + 1, pieces: before.pieces.map((v) => this.withCentres(v)), laps } });
  }

  private tableDrag: {
    gesture: number;
    kind: 'margin' | 'hem' | 'spread';
    piece: number;
    curve: number;
    from: number;
    at: number;
    /** For the opening: the way the edge leaves its end (unit, table), where the press was (table, mm) and the length of the edge before the opening. */
    out?: [number, number];
    start?: [number, number];
    base?: number;
  } | null = null;

  /** Like the core: a margin takes the allowance from the distance to the seam line (1 mm steps), a hem the drop from the vertical travel (5 mm steps). */
  private startTableDrag(gesture: number, atMm: [number, number], target: PatternTarget): NonNullable<FakeClient['tableDrag']> | null {
    if (target.type === 'spread') return this.startSpreadDrag(gesture, atMm, target.edge.piece, target.edge.curve, target.end);
    if (target.type !== 'margin' && target.type !== 'edge') return null;
    const piece = this.getState()?.pattern.pieces.find((p) => p.id === target.piece);
    const edges = piece?.edges.filter((e) => e.curve === target.curve) ?? [];
    if (piece === undefined || edges.length === 0) return null;
    if (target.type === 'margin') {
      const grab = this.seamDistance(target.piece, target.curve, atMm);
      return { gesture, kind: 'margin', piece: target.piece, curve: target.curve, from: edges.find((e) => e.kind !== 'dart')?.allowanceMm ?? 10, at: grab };
    }
    if (!edges.some((e) => e.hem)) return null;
    return { gesture, kind: 'hem', piece: target.piece, curve: target.curve, from: edges[0]?.dropMm ?? 0, at: atMm[1] };
  }

  /** The opening: the ratio follows the finger along the edge, away from the other end (like the core, which also snaps to ×1 and the quarters; the fake steps by 0.05). */
  private startSpreadDrag(gesture: number, atMm: [number, number], piece: number, curve: number, end: 'first' | 'last'): NonNullable<FakeClient['tableDrag']> | null {
    const view = this.getState()?.pattern.pieces.find((p) => p.id === piece);
    const stretches = view?.edges.filter((e) => e.curve === curve && (e.kind === 'free' || e.kind === 'seam')) ?? [];
    const stretch = end === 'first' ? stretches[0] : stretches[stretches.length - 1];
    if (view === undefined || stretch === undefined || stretch.span.count < 2) return null;
    const g = this.patternGeometry;
    const i = end === 'first' ? stretch.span.offset : stretch.span.offset + stretch.span.count - 1;
    const j = end === 'first' ? i + 1 : i - 1;
    const [dx, dy] = [(g[2 * i] ?? 0) - (g[2 * j] ?? 0), (g[2 * i + 1] ?? 0) - (g[2 * j + 1] ?? 0)];
    const len = Math.hypot(dx, dy) || 1;
    const base = stretches.reduce((sum, e) => sum + e.lenMm / e.spread, 0);
    return { gesture, kind: 'spread', piece, curve, from: this.spreadRatio(piece, curve), at: 0, out: [dx / len, dy / len], start: atMm, base };
  }

  private moveTableDrag(gesture: number, atMm: [number, number]): void {
    const d = this.tableDrag;
    if (d === null || d.gesture !== gesture) return;
    if (d.kind === 'spread') {
      const travel = (atMm[0] - (d.start?.[0] ?? 0)) * (d.out?.[0] ?? 0) + (atMm[1] - (d.start?.[1] ?? 0)) * (d.out?.[1] ?? 0);
      const ratio = Math.min(6, Math.max(1, Math.round((d.from + travel / (d.base ?? 1)) * 20) / 20));
      // Like the core: the value goes on being written past what the piece bears; the refusal comes with it.
      this.setSpread(d.piece, d.curve, ratio);
      return;
    }
    const step = (v: number, k: number, max: number): number => Math.min(max, Math.max(0, Math.round(v / k) * k));
    if (d.kind === 'margin') this.setAllowance(d.piece, d.curve, step(d.from + this.seamDistance(d.piece, d.curve, atMm) - d.at, 1, 50));
    else this.setDrop(d.curve, step(d.from + atMm[1] - d.at, 5, 1500));
  }

  /** Signed distance of a table point from the seam line of an edge (positive outside the piece), by its nearest segment. */
  private seamDistance(pieceId: number, curve: number, atMm: [number, number]): number {
    const piece = this.getState()?.pattern.pieces.find((p) => p.id === pieceId);
    const g = this.patternGeometry;
    let best = Infinity;
    let signed = 0;
    for (const e of piece?.edges ?? []) {
      if (e.curve !== curve || e.kind === 'dart') continue;
      for (let i = e.span.offset + 1; i < e.span.offset + e.span.count; i++) {
        const [ax, ay, bx, by] = [g[2 * i - 2] ?? 0, g[2 * i - 1] ?? 0, g[2 * i] ?? 0, g[2 * i + 1] ?? 0];
        const px = atMm[0] - (piece?.atMm[0] ?? 0);
        const py = atMm[1] - (piece?.atMm[1] ?? 0);
        const len2 = (bx - ax) ** 2 + (by - ay) ** 2;
        const t = len2 > 0 ? Math.min(1, Math.max(0, ((px - ax) * (bx - ax) + (py - ay) * (by - ay)) / len2)) : 0;
        const dist = Math.hypot(px - (ax + t * (bx - ax)), py - (ay + t * (by - ay)));
        if (dist < best) {
          best = dist;
          const len = Math.sqrt(len2) || 1;
          signed = ((px - ax) * -(by - ay) + (py - ay) * (bx - ax)) / len >= 0 ? dist : -dist;
        }
      }
    }
    return signed;
  }

  private setAllowance(piece: number, curve: number, mm: number | null): void {
    // Like the core: 0 to 50 mm, `null` the default of 10; the edge of a dart has none.
    if (mm !== null && !(mm >= 0 && mm <= 50)) {
      this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason: 'outOfRange', detail: '' }] });
      return;
    }
    this.editTable((view) =>
      view.id !== piece ? view : { ...view, edges: view.edges.map((e) => (e.curve === curve && e.kind !== 'dart' ? { ...e, allowanceMm: mm ?? 10 } : e)) },
    );
  }

  /**
   * Like the core: a ratio in [1, 6] (`notFinite`, `outOfRange`), then an edge of a piece that
   * exists along a line of the user, never a centre (`unknownId`); 1 or `null` is no setting.
   */
  private setSpread(piece: number, curve: number, ratio: number | null): void {
    if (ratio !== null && !Number.isFinite(ratio)) return this.rejectEdit('notFinite');
    if (ratio !== null && !(ratio >= 1 && ratio <= 6)) return this.rejectEdit('outOfRange');
    if (!this.userEdge(piece, curve)) return this.rejectEdit('unknownId');
    const stored = ratio === null || ratio === 1 ? null : ratio;
    // Like the core: a hem is one value for every piece that has a hem on the line.
    const all = this.getState()?.pattern.pieces ?? [];
    const hemmed = all.find((v) => v.id === piece)?.edges.some((e) => e.curve === curve && e.hem) ?? false;
    const targets = hemmed ? all.filter((v) => v.edges.some((e) => e.curve === curve && e.hem)).map((v) => v.id) : [piece];
    if (!targets.includes(piece)) targets.push(piece);
    let changed = false;
    for (const id of targets) {
      const key = `${id}/${curve}`;
      if ((this.spreads.get(key) ?? null) === stored) continue;
      changed = true;
      if (stored === null) this.spreads.delete(key);
      else this.spreads.set(key, stored);
    }
    if (!changed) return;
    this.setHistory({ canUndo: true, undoLabel: { type: 'setSpread' }, canRedo: false, redoLabel: null });
    this.showOpening();
  }

  /** The ratio above which the fake table refuses an opening (the core refuses when the outline would cross itself). */
  static readonly REFUSED_ABOVE = 3;

  /**
   * The table as the core would draw it with the settings of `spreads` and `gathered`: every
   * openable stretch longer by its ratio (`lenMm`), a hem's turn (90 degrees at ×2), the gathering,
   * the lengths sewn of the seams; a ratio above {@link REFUSED_ABOVE} is refused, the piece
   * shown closed with `spreadRefused`.
   */
  private showOpening(): void {
    const pattern = this.getState()?.pattern;
    if (!pattern) return;
    const pieces = pattern.pieces.map((view) => {
      const refusedAt = view.edges.find((e) => (this.spreads.get(`${view.id}/${e.curve}`) ?? 1) > FakeClient.REFUSED_ABOVE);
      const refused: PatternRefusal | null =
        refusedAt !== undefined
          ? // Like the core, roughly: a hem's fan too wide for the piece, any other edge crossing itself.
            { type: 'spreadRefused', curve: refusedAt.curve, piece: view.id, why: refusedAt.hem ? 'turn' : 'crossing' }
          : view.refused?.type === 'spreadRefused'
            ? null
            : view.refused;
      const edges = view.edges.map((e) => {
        const base = e.lenMm / e.spread;
        const asked = e.kind === 'free' || e.kind === 'seam' ? (this.spreads.get(`${view.id}/${e.curve}`) ?? 1) : 1;
        const r = refusedAt !== undefined ? 1 : asked;
        const gathered = r > 1 && (e.kind === 'seam' || this.gathered.has(`${view.id}/${e.curve}`));
        return {
          ...e,
          lenMm: base * r,
          spread: r,
          turnDeg: e.hem && r > 1 ? (r - 1) * 90 : 0,
          gather: gathered ? { fromMm: base * r, toMm: base, ease: r < 1.1 } : null,
          // Limit of the fake: the hem is read as a fan of 90 degrees at x2 and the whole garment as 4 times it (a skirt of four pieces).
          // It is a stand-in for the screenshots and the UI tests, not the core: no test may take it for the real turn of a garment.
          wheelDeg: e.hem && r > 1 && !gathered ? (r - 1) * 90 * 4 : 0,
          asked: e.kind === 'free' || e.kind === 'seam' ? (asked > 1 ? (e.hem ? { type: 'fan' as const, deg: (asked - 1) * 90 } : { type: 'ratio' as const, ratio: asked }) : null) : null,
          gathered: e.kind === 'free' && this.gathered.has(`${view.id}/${e.curve}`),
        };
      });
      return { ...view, edges, refused };
    });
    const seams = pattern.seams.map((seam) => ({
      ...seam,
      sewnMm: seam.sides.map((side) => {
        const e = pieces.find((v) => v.id === side.piece)?.edges[side.edge];
        return e === undefined ? 0 : e.gather === null ? e.lenMm : e.gather.toMm;
      }) as [number, number],
    }));
    this.push({ pattern: { ...pattern, revision: pattern.revision + 1, pieces, seams } });
  }

  /** Like the core: an edge of a piece that exists along a line of the user (`unknownId`). */
  private setGathered(piece: number, curve: number, on: boolean): void {
    if (!this.userEdge(piece, curve)) return this.rejectEdit('unknownId');
    const key = `${piece}/${curve}`;
    if (this.gathered.has(key) === on) return;
    if (on) this.gathered.add(key);
    else this.gathered.delete(key);
    this.setHistory({ canUndo: true, undoLabel: { type: 'setGathered' }, canRedo: false, redoLabel: null });
    this.showOpening();
  }

  /** The piece exists and `curve` is a line of the user, not a centre. */
  private userEdge(piece: number, curve: number): boolean {
    const state = this.getState();
    return (
      (state?.pieces.pieces.some((p) => p.id === piece) ?? false) &&
      (state?.lines.curves.some((c) => c.id === curve) ?? false)
    );
  }

  private rejectEdit(reason: 'notFinite' | 'outOfRange' | 'unknownId'): void {
    this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason, detail: '' }] });
  }

  private setCentre(piece: number, curve: number, kind: CentreKind | null): void {
    // Like the core: only a centre (`outOfRange`), of a piece that exists, with the mirror on
    // (`unknownId`); the fold on the centre front is the default, no setting.
    const reject = (reason: 'outOfRange' | 'unknownId'): void => {
      this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason, detail: '' }] });
    };
    if (curve !== CENTRE_FRONT && curve !== CENTRE_BACK) return reject('outOfRange');
    const state = this.getState();
    if (!(state?.pieces.pieces.some((p) => p.id === piece) ?? false) || !(state?.lines.symmetry ?? false)) return reject('unknownId');
    const key = `${piece}/${curve}`;
    const stored = kind === null || (kind === 'fold' && curve === CENTRE_FRONT) ? null : kind;
    if ((this.centres.get(key) ?? null) === stored) return;
    if (stored === null) this.centres.delete(key);
    else this.centres.set(key, stored);
    this.setHistory({ canUndo: true, undoLabel: { type: 'setCentre' }, canRedo: false, redoLabel: null });
    // A new table revision, as the core sends when a setting of the edges changes: the kinds
    // of the centres of the piece, its margins on the fold, its other half, its seam with its
    // copy, how it is cut.
    const pattern = this.getState()?.pattern;
    if (!pattern) return;
    const pieces = pattern.pieces.map((view) => (view.id === piece ? this.withCentres(view) : view));
    const seams = pattern.seams.filter((s) => !(s.sides[0].piece === piece && s.sides[1].piece === piece && s.sides[0].edge === s.sides[1].edge));
    const shown = pieces.find((v) => v.id === piece);
    shown?.edges.forEach((e, edge) => {
      if (e.kind === 'centreSeam') seams.push({ label: seams.length, kind: 'join', sides: [{ piece, edge }, { piece, edge }], diffMm: null, sewnMm: [e.lenMm, e.lenMm] });
    });
    this.push({ pattern: { ...pattern, revision: pattern.revision + 1, pieces, seams } });
    const cut = shown?.edges.some((e) => e.kind === 'fold') ? 'fold' : 'pair';
    const copies: Copies = cut === 'fold' ? 'one' : 'mirroredPair';
    this.setPieces((this.getState()?.pieces.pieces ?? []).map((p) => (p.id === piece ? { ...p, cut, copies } : p)));
  }

  /** `view` with the kinds of its centre edges as {@link centreKind} says. */
  private withCentres(view: PatternPieceView): PatternPieceView {
    const both = view.edges.some((e) => e.centre === CENTRE_FRONT) && view.edges.some((e) => e.centre === CENTRE_BACK);
    const kindOf = { fold: 'fold', seam: 'centreSeam', open: 'centreOpen' } as const;
    const edges = view.edges.map((e) => {
      if (e.centre === null) return e;
      const set = this.centreKind(view.id, e.centre, both);
      // Buttoned: an open edge to all else, as in the core.
      const kind: PatternEdgeKind = typeof set === 'string' ? kindOf[set] : 'centreOpen';
      return { ...e, kind, allowanceMm: kind === 'fold' ? 0 : e.allowanceMm || 10 };
    });
    const fold = edges.some((e) => e.kind === 'fold');
    const unfolded = fold ? (this.unfolded.get(view.id) ?? { offset: 0, count: 0 }) : { offset: 0, count: 0 };
    return { ...view, edges, unfolded, copies: fold ? 'one' : 'mirroredPair' };
  }

  private setDrop(curve: number, mm: number): void {
    // Like the core: every free stretch along the line, on every piece.
    if (!(mm >= 0 && mm <= 1500)) {
      this.store.apply({ revision: ++this.revision, events: [{ type: 'commandRejected', reason: 'outOfRange', detail: '' }] });
      return;
    }
    this.editTable((view) => ({ ...view, edges: view.edges.map((e) => (e.curve === curve && e.kind === 'free' ? { ...e, dropMm: mm } : e)) }));
    // The line says its drop too (the contextual bar of Linee).
    const lines = this.getState()?.lines;
    if (lines) this.push({ lines: { ...lines, curves: lines.curves.map((c) => (c.id === curve ? { ...c, dropMm: mm } : c)) } });
  }

  /** The table with `change` applied to each piece, as a new revision (same geometry). */
  private editTable(change: (view: PatternPieceView) => PatternPieceView): void {
    const pattern = this.getState()?.pattern;
    if (!pattern) return;
    this.push({ pattern: { ...pattern, revision: pattern.revision + 1, pieces: pattern.pieces.map(change) } });
  }

  setInteraction(change: Partial<InteractionView>): void {
    this.interaction = { ...this.interaction, ...change };
    this.interaction = { ...this.interaction, ...this.chips() };
    this.push({ interaction: this.interaction });
  }

  subscribe = this.store.subscribe;
  getState = this.store.getState;
  getRevision = this.store.getRevision;
  private patternGeometry: Float32Array = new Float32Array(0);
  getPatternGeometry = (): Float32Array => this.patternGeometry;
  /** The paper of the print preview, while it is on. */
  printPreview: Paper | null = null;
  private exported: Uint8Array = new Uint8Array(0);
  takeExport = (): Uint8Array => {
    const bytes = this.exported;
    this.exported = new Uint8Array(0);
    return bytes;
  };
  /** The document as the last `loadDocument` gave it: what `saveDocument` writes. */
  document: unknown = { avatar: { base: FAKE_BODY.base } };
  private saved = '';
  takeDocument = (): string => {
    const json = this.saved;
    this.saved = '';
    return json;
  };
  getFailure = this.store.getFailure;
  beginGesture(): number {
    return ++this.gesture;
  }
  private readonly beforeFrameListeners = new Set<() => void>();
  beforeFrame = (listener: () => void): (() => void) => {
    this.beforeFrameListeners.add(listener);
    return () => this.beforeFrameListeners.delete(listener);
  };
  /** Test helper: one animation frame of the real client: the hooks, then `core` (the core's frame). */
  runFrame(core: () => void = () => {}): void {
    for (const l of [...this.beforeFrameListeners]) l();
    core();
  }
  onEvent = this.store.onEvent;
  resize(): void {}
  destroy(): void {}
}

/** The `format` of a project file (`mou_core::file::FILE_FORMAT`). */
export const FILE_FORMAT = 'moulage-project';
/** The body of the core (`Engine::body_stamp`): real project files open in the fake too. */
export const FAKE_BODY = { base: 1, topology: '078e57a6600d6b4b' };

/**
 * The checks of `mou_core::file::read_project`, in the same order (JSON, format, schema,
 * body, document), without those of the document itself: a project file of schema 1 on
 * {@link FAKE_BODY}, or a bare document on its base body.
 */
export function readProject(json: string): { document: unknown } | { refusal: DocumentRefusal } {
  let value: unknown;
  try {
    value = JSON.parse(json);
  } catch {
    return { refusal: { type: 'notAProject' } };
  }
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return { refusal: { type: 'notAProject' } };
  const file = value as Record<string, unknown>;
  if (!('format' in file)) {
    const avatar = file.avatar as { base?: unknown } | undefined;
    if (typeof avatar !== 'object' || avatar === null) return { refusal: { type: 'notAProject' } };
    return avatar.base === FAKE_BODY.base ? { document: file } : { refusal: { type: 'otherBody' } };
  }
  if (file.format !== FILE_FORMAT) return { refusal: { type: 'notAProject' } };
  const { schema, body, document } = file;
  if (typeof schema !== 'number' || !Number.isInteger(schema) || schema < 1) return { refusal: { type: 'invalid' } };
  if (schema > 1) return { refusal: { type: 'newer', schema } };
  const stamp = body as { base?: unknown; topology?: unknown } | undefined;
  if (typeof stamp !== 'object' || stamp === null || typeof stamp.base !== 'number' || typeof stamp.topology !== 'string' || !/^[0-9a-f]{16}$/.test(stamp.topology)) {
    return { refusal: { type: 'invalid' } };
  }
  if (stamp.base !== FAKE_BODY.base || stamp.topology !== FAKE_BODY.topology) return { refusal: { type: 'otherBody' } };
  if (typeof document !== 'object' || document === null || Array.isArray(document)) return { refusal: { type: 'invalid' } };
  return { document };
}

/** Printable area of a sheet, the step of the grid, and whether a piece may span sheets: as `mou_pattern::sheet::Paper`. */
const PAPER: Record<Paper, { area: [number, number]; step: [number, number]; tiles: boolean }> = {
  a4: { area: [194, 281], step: [184, 271], tiles: true },
  a0: { area: [821, 1169], step: [821, 1169], tiles: false },
};

/**
 * A plausible print preview of `pattern` on `paper` (the layout of the core is more careful):
 * the pieces in one row by the boxes of their cut lines, 5 mm from the edge and 15 mm apart,
 * the sheets of the grid they touch. A piece that flips or overlaps blocks the print; on A0 a
 * piece larger than a sheet is `tooLarge`.
 */
export function samplePages(pattern: Omit<PatternView, 'revision'>, geometry: Float32Array, paper: Paper): PagesView {
  const { area, step, tiles } = PAPER[paper];
  const empty: PagesView = { paper, sizeMm: [0, 0], rows: 0, cols: 0, sheets: [], pieces: [], blocked: null, warnings: printWarnings(pattern) };
  if (pattern.pieces.length === 0) return { ...empty, blocked: { type: 'noPieces' } };
  const bad = pattern.pieces.find((p) => p.issue === 'flipped' || p.issue === 'overlap');
  const unfoldable = pattern.pieces.find((p) => p.refused?.type === 'notOnFold');
  const blocked: NotPrintable | null =
    bad !== undefined
      ? bad.issue === 'flipped'
        ? { type: 'flipped', piece: bad.id }
        : { type: 'overlap', piece: bad.id }
      : unfoldable?.refused?.type === 'notOnFold'
        ? { type: 'notOnFold', piece: unfoldable.id, why: unfoldable.refused.why }
        : null;
  const boxes = pattern.pieces.map((p) => {
    const span = p.cutLine.count > 0 ? p.cutLine : p.outline;
    let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
    for (let i = span.offset; i < span.offset + span.count; i++) {
      const [x, y] = [geometry[2 * i] ?? 0, geometry[2 * i + 1] ?? 0];
      [x0, y0, x1, y1] = [Math.min(x0, x), Math.min(y0, y), Math.max(x1, x), Math.max(y1, y)];
    }
    return { id: p.id, x0, y0, w: x1 - x0, h: y1 - y0 };
  });
  const large = boxes.find((b) => !tiles && (b.w + 10 > area[0] || b.h + 10 > area[1]));
  if (large !== undefined) return { ...empty, blocked: blocked ?? { type: 'tooLarge', piece: large.id } };
  let x = 5;
  const placed = boxes.map((b) => {
    const at: [number, number] = [x - b.x0, 5 - b.y0];
    const rect: [number, number, number, number] = [x, 5, x + b.w, 5 + b.h];
    x += b.w + 15;
    return { id: b.id, at, rect };
  });
  const width = x - 15 + 5;
  const height = Math.max(...boxes.map((b) => b.h)) + 10;
  // On A0 the pieces that do not fit across go one sheet down, as the core stacks them.
  if (!tiles && width > area[0]) {
    let y = 0;
    for (const [k, p] of placed.entries()) {
      const b = boxes[k]!;
      p.at = [5 - b.x0, y + 5 - b.y0];
      p.rect = [5, y + 5, 5 + b.w, y + 5 + b.h];
      y += step[1];
    }
  }
  const right = Math.max(...placed.map((p) => p.rect[2])) + 5;
  const bottom = Math.max(...placed.map((p) => p.rect[3])) + 5;
  const cols = tiles ? Math.max(1, Math.ceil((right - area[0]) / step[0]) + 1) : 1;
  const rows = Math.max(1, Math.ceil((Math.max(bottom, height) - area[1]) / step[1]) + 1);
  const sheets = [];
  for (let row = 0; row < rows; row++) {
    for (let col = 0; col < cols; col++) {
      const min: [number, number] = [col * step[0], row * step[1]];
      const max: [number, number] = [min[0] + area[0], min[1] + area[1]];
      const touched = placed.some((p) => p.rect[0] < max[0] && p.rect[2] > min[0] && p.rect[1] < max[1] && p.rect[3] > min[1]);
      if (touched) sheets.push({ row, col, minMm: min, maxMm: max });
    }
  }
  return {
    paper,
    sizeMm: [(cols - 1) * step[0] + area[0], (rows - 1) * step[1] + area[1]],
    rows,
    cols,
    sheets,
    pieces: placed.map((p) => ({ id: p.id, atMm: p.at, turned: false })),
    blocked,
    warnings: printWarnings(pattern),
    // As `exportPdf` makes it: the cover, and a page for each sheet.
    ...(blocked === null ? { pdf: { sheets: sheets.length, instructions: 1 } } : {}),
  };
}

/**
 * What the core lists for the print without stopping it (`PagesView.warnings`, the same in
 * `exportReady`), in its order: pieces that pull or are off, in the order of the table;
 * seams whose sides differ, by letter; the notes (`snug`, `loose`). On the sample table
 * nothing pulls and the seam matches, so the list is empty; `setPattern` with a `tight`
 * piece or a seam with `diffMm` shows one.
 */
export function printWarnings(pattern: Pick<PatternView, 'pieces' | 'seams'>): PrintWarning[] {
  const out: PrintWarning[] = [];
  for (const p of pattern.pieces) {
    if (p.issue === 'tight') out.push({ type: 'tight', piece: p.id, pct: p.tightPct });
    else if (p.issue === 'edgeOff') out.push({ type: 'edgeOff', piece: p.id });
  }
  for (const s of pattern.seams) {
    if (s.diffMm !== null) out.push({ type: 'seamOff', label: s.label, pieces: [s.sides[0].piece, s.sides[1].piece], diffMm: s.diffMm });
  }
  for (const p of pattern.pieces) {
    if (p.issue === 'snug') out.push({ type: 'snug', piece: p.id, pct: p.tightPct });
    else if (p.issue === 'loose') out.push({ type: 'loose', piece: p.id, pct: p.loosePct });
  }
  return out;
}

/** A small file that starts like a PDF and has `pages` pages: enough for the download and its tests. */
function fakePdf(title: string, pages: number): Uint8Array {
  const kids = Array.from({ length: pages }, (_, i) => `${i + 3} 0 R`).join(' ');
  const page = (i: number) => `${i + 3} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595.276 841.89] >>\nendobj\n`;
  const text =
    `%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n` +
    `2 0 obj\n<< /Type /Pages /Kids [${kids}] /Count ${pages} >>\nendobj\n` +
    Array.from({ length: pages }, (_, i) => page(i)).join('') +
    `% ${title.replace(/[^\x20-\x7e]/g, '?')}\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n`;
  return new TextEncoder().encode(text);
}

/** A piece of the sample table: its edges as polylines in the frame of the piece. */
export interface SamplePiece {
  view: PieceView;
  atMm: [number, number];
  tightPct: number;
  loosePct: number;
  edges: { curve: number; kind: PatternEdgeKind; allowanceMm: number; centre?: number; points: [number, number][] }[];
  /** The grain line, lower end then upper end. */
  grain: [[number, number], [number, number]];
}

/** `points` moved `dx` to the right. */
function shifted(points: Point[], dx: number): Point[] {
  return points.map(([x, y]) => [x + dx, y]);
}

/**
 * The other half of a piece on the fold, as the core sends it (`unfolded`): the outline
 * `outline` (closed, counterclockwise) mirrored about the upright fold at `x`, from where the
 * outline comes onto the fold (`from`, its index) back round to where it leaves it (`to`).
 */
function otherHalf(outline: Point[], x: number, from: number, to: number): Point[] {
  const ring = outline.length - 1;
  const out: Point[] = [];
  for (let k = from; ; k = (k + ring - 1) % ring) {
    const [px, py] = outline[k] as Point;
    out.push([2 * x - px, py]);
    if (k === to) break;
  }
  return out;
}

/** Length of a polyline, mm, as the core measures it (in `f32`, like the buffer). */
function polylineLength(points: Float32Array, offset: number, count: number): number {
  let len = 0;
  for (let i = offset + 1; i < offset + count; i++) {
    const at = (k: number): number => points[k] ?? NaN;
    len += Math.hypot(at(2 * i) - at(2 * i - 2), at(2 * i + 1) - at(2 * i - 1));
  }
  return len;
}

type Point = [number, number];

/**
 * Outward unit normal of the segment `a → b` of an outline that is counterclockwise on the
 * table (y downwards): the left side in the usual orientation, `(-dy, dx)`.
 */
function outward(a: Point, b: Point): Point {
  const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
  return [-(b[1] - a[1]) / len, (b[0] - a[0]) / len];
}

/**
 * A plausible cut line: every segment of the closed outline `points` moved out by its
 * allowance (`widths`, one per segment), the corners mitred. Good enough for the convex
 * sample pieces; the core uses a union of strips (D37).
 */
function cutLine(points: Point[], widths: number[]): Point[] {
  const n = points.length - 1; // closed: the last point is the first
  const line = (k: number): [Point, Point] => {
    const a = points[k] as Point;
    const b = points[k + 1] as Point;
    const [nx, ny] = outward(a, b);
    const w = widths[k] ?? 0;
    return [
      [a[0] + nx * w, a[1] + ny * w],
      [b[0] + nx * w, b[1] + ny * w],
    ];
  };
  const out: Point[] = [];
  for (let k = 0; k < n; k++) {
    const [p1, p2] = line((k + n - 1) % n);
    const [q1, q2] = line(k);
    const d1: Point = [p2[0] - p1[0], p2[1] - p1[1]];
    const d2: Point = [q2[0] - q1[0], q2[1] - q1[1]];
    const den = d1[0] * d2[1] - d1[1] * d2[0];
    if (Math.abs(den) < 1e-9) {
      out.push(q1);
    } else {
      const t = ((q1[0] - p1[0]) * d2[1] - (q1[1] - p1[1]) * d2[0]) / den;
      out.push([p1[0] + t * d1[0], p1[1] + t * d1[1]]);
    }
  }
  out.push(out[0] as Point);
  return out;
}

/** The point at arc length `s` along `points`, and the outward normal there. */
function along(points: Point[], s: number): [Point, Point] {
  let rest = s;
  for (let i = 0; i + 1 < points.length; i++) {
    const a = points[i] as Point;
    const b = points[i + 1] as Point;
    const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
    if (rest <= len || i + 2 === points.length) {
      const t = len > 0 ? Math.min(rest / len, 1) : 0;
      return [[a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])], outward(a, b)];
    }
    rest -= len;
  }
  return [points[0] as Point, [0, 0]];
}

/** Notches every 100 mm of a seam, measured from the end `fromEnd` of `points`: pairs of points, the tick 5 mm outwards. */
function notches(points: Point[], fromEnd: boolean): Point[] {
  const walk = fromEnd ? [...points].reverse() : points;
  let total = 0;
  for (let i = 0; i + 1 < walk.length; i++) total += Math.hypot((walk[i + 1] as Point)[0] - (walk[i] as Point)[0], (walk[i + 1] as Point)[1] - (walk[i] as Point)[1]);
  const out: Point[] = [];
  for (let s = 100; s < total - 15; s += 100) {
    const [p, n] = along(walk, s);
    // Walked backwards, the left side is the inside: the outward normal turns round.
    const k = fromEnd ? -5 : 5;
    out.push(p, [p[0] + k * n[0], p[1] + k * n[1]]);
  }
  return out;
}

/** The pieces of a sample as the core sends them, with their geometry; `hems` are the lines of its hems. */
export function layPieces(samples: readonly SamplePiece[], hems: readonly number[]): { pieces: PatternPieceView[]; geometry: Float32Array } {
  const coords: number[] = [];
  const push = (points: Point[]): Span => {
    const offset = coords.length / 2;
    for (const [x, y] of points) coords.push(x, y);
    return { offset, count: points.length };
  };
  const pieces: PatternPieceView[] = samples.map((sample) => {
    const start = coords.length / 2;
    const edges: PatternEdgeView[] = [];
    const outline: Point[] = [];
    const widths: number[] = [];
    sample.edges.forEach((edge, k) => {
      // Each stretch starts at the last point of the previous one: it is written once.
      const points = k === 0 ? edge.points : edge.points.slice(1);
      const offset = coords.length / 2 - (k === 0 ? 0 : 1);
      for (const [x, y] of points) coords.push(x, y);
      outline.push(...points);
      for (let i = 1; i < edge.points.length; i++) widths.push(edge.allowanceMm);
      edges.push({
        curve: edge.curve,
        kind: edge.kind,
        span: { offset, count: edge.points.length },
        lenMm: 0,
        allowanceMm: edge.allowanceMm,
        dropMm: 0,
        hem: hems.includes(edge.curve),
        centre: edge.centre ?? null,
        // Not opened: the fake table does not open edges (M3-T25 draws them).
        spread: 1,
        turnDeg: 0,
        gather: null,
        asked: null,
        gathered: false,
        wheelDeg: 0,
        // The fake has no piece sewn to itself: every free stretch and seam opens.
        opens: edge.kind === 'free' || edge.kind === 'seam',
      });
    });
    const outlineSpan = { offset: start, count: coords.length / 2 - start };
    const cut = push(cutLine(outline, widths));
    // The first seam (the side): from the waist on both pieces (the end of the front's, the start of the back's).
    const seam = sample.edges.find((e) => e.kind === 'seam');
    const notchSpan = push(seam ? notches(seam.points, sample.view.id === 0) : []);
    const grain = push(sample.grain);
    // On the fold (its first edge): the other half, from where the outline comes onto the fold
    // round to where it leaves it, mirrored.
    const onFold = sample.edges[0]?.kind === 'fold';
    const foldX = sample.edges[0]?.points[0]?.[0] ?? 0;
    const unfolded = push(onFold ? otherHalf(outline, foldX, 0, 1) : []);
    return {
      id: sample.view.id,
      atMm: sample.atMm,
      stale: false,
      issue: null,
      tightPct: sample.tightPct,
      loosePct: sample.loosePct,
      outline: outlineSpan,
      edges,
      cutLine: cut,
      notches: notchSpan,
      grain,
      unfolded,
      copies: sample.view.copies as Copies,
      refused: null,
    };
  });
  const geometry = new Float32Array(coords);
  for (const piece of pieces) {
    for (const edge of piece.edges) edge.lenMm = polylineLength(geometry, edge.span.offset, edge.span.count);
  }
  return { pieces, geometry };
}

/**
 * A plausible table for developing and testing the pattern view without the core: the front
 * and the back of a straight skirt, 265 × 600 mm, as the pattern scene will send them. Each
 * outline is closed and counterclockwise on the table; the side seam is the same line on both
 * pieces, so its two stretches have the same length, letter A, a notch every 100 mm from the
 * waist; waist, hem and the two centre lines are free edges. The waist of the back rises in
 * the middle and dips 8 mm at the centre. Allowances: 15 mm at the side, 30 mm at the hem,
 * 10 mm elsewhere. The back is cut as a mirrored pair. With `mirrored` (M3-T11, M3-T16) the
 * two centre lines are the centres of the body (`CENTRE_FRONT`, `CENTRE_BACK`), not lines of the
 * user, and the mirror is on: the front is on the fold (no margin there; its other half,
 * `unfolded`, to its left, inside its frame), the back is sewn to its mirrored copy at the centre
 * back (a seam of the piece with itself, letter B), and a third piece, "Cinturino", a waistband
 * 350 × 40 mm along line 5, is on the fold at the centre front and open at the centre back.
 */
export function sampleTable(mirrored = false): { pieces: PieceView[]; lines: LinesView; pattern: Omit<PatternView, 'revision'>; geometry: Float32Array } {
  // Curves: 0 waist, 1 hem, 2 right side, 3 centre front, 4 centre back.
  const side: Point[] = [
    [265, 600],
    [256, 360],
    [246, 120],
    [240, 60],
    [230, 12],
  ];
  const mirror = (p: Point): Point => [265 - p[0], p[1]];
  // On the fold the front leaves room to its left for its other half.
  const fold = mirrored ? 300 : 0;
  const samples: SamplePiece[] = [
    {
      view: { id: 0, name: 'Davanti', copies: 'one', cut: mirrored ? 'fold' : 'one', color: 0x4e79a7, status: { type: 'ok' }, areaMm2: 159_000 },
      atMm: [30, 30],
      tightPct: 1.8,
      loosePct: 0.6,
      edges: [
        mirrored
          ? { curve: CENTRE_FRONT, kind: 'fold', allowanceMm: 0, centre: CENTRE_FRONT, points: shifted([[0, 0], [0, 590]], fold) }
          : { curve: 3, kind: 'free', allowanceMm: 10, points: [[0, 0], [0, 590]] },
        { curve: 1, kind: 'free', allowanceMm: 30, points: shifted([[0, 590], [130, 594], [265, 600]], fold) },
        { curve: 2, kind: 'seam', allowanceMm: 15, points: shifted(side, fold) },
        { curve: 0, kind: 'free', allowanceMm: 10, points: shifted([[230, 12], [160, 4], [80, 1], [0, 0]], fold) },
      ],
      grain: [
        [130 + fold, 520],
        [130 + fold, 80],
      ],
    },
    {
      view: { id: 1, name: 'Dietro', copies: 'mirroredPair', cut: 'pair', color: 0xf28e2b, status: { type: 'ok' }, areaMm2: 157_000 },
      atMm: mirrored ? [640, 30] : [355, 30],
      tightPct: 2.1,
      loosePct: 0.9,
      edges: [
        // Down the side seam: the mirror of the front's, walked the other way.
        { curve: 2, kind: 'seam', allowanceMm: 15, points: [...side].reverse().map(mirror) },
        { curve: 1, kind: 'free', allowanceMm: 30, points: [[0, 600], [135, 594], [265, 590]] },
        mirrored
          ? { curve: CENTRE_BACK, kind: 'centreSeam', allowanceMm: 10, centre: CENTRE_BACK, points: [[265, 590], [265, 8]] }
          : { curve: 4, kind: 'free', allowanceMm: 10, points: [[265, 590], [265, 8]] },
        { curve: 0, kind: 'free', allowanceMm: 10, points: [[265, 8], [185, 4], [105, 0], [35, 12]] },
      ],
      grain: [
        [135, 520],
        [135, 80],
      ],
    },
  ];
  if (mirrored) {
    // The waistband: on the fold at the centre front (its other half to the left), open at the
    // centre back; 10 mm down in its frame for the margin of its top.
    const band = 360;
    samples.push({
      view: { id: 2, name: 'Cinturino', copies: 'one', cut: 'fold', color: 0x59a14f, status: { type: 'ok' }, areaMm2: 14_000 },
      atMm: [30, 700],
      tightPct: 0,
      loosePct: 0,
      edges: [
        { curve: CENTRE_FRONT, kind: 'fold', allowanceMm: 0, centre: CENTRE_FRONT, points: shifted([[0, 10], [0, 50]], band) },
        { curve: 0, kind: 'free', allowanceMm: 10, points: shifted([[0, 50], [350, 50]], band) },
        { curve: CENTRE_BACK, kind: 'centreOpen', allowanceMm: 10, centre: CENTRE_BACK, points: shifted([[350, 50], [350, 10]], band) },
        { curve: 5, kind: 'free', allowanceMm: 10, points: shifted([[350, 10], [0, 10]], band) },
      ],
      grain: [
        [band + 175, 45],
        [band + 175, 15],
      ],
    });
  }

  const { pieces, geometry } = layPieces(samples, [1]);
  const seams: SeamView[] = [
    {
      label: 0,
      kind: 'join',
      sides: [
        { piece: 1, edge: 0 },
        { piece: 0, edge: 2 },
      ],
      diffMm: null,
      sewnMm: [pieces[1]!.edges[0]!.lenMm, pieces[0]!.edges[2]!.lenMm],
    },
  ];
  // The back sewn to its mirrored copy at the centre back: one seam, the same edge on both sides.
  if (mirrored) {
    const centre = pieces[1]!.edges[2]!.lenMm;
    seams.push({ label: 1, kind: 'join', sides: [{ piece: 1, edge: 2 }, { piece: 1, edge: 2 }], diffMm: null, sewnMm: [centre, centre] });
  }
  const curve = (id: number, closed: boolean, lengthMm: number): CurveView => ({
    id,
    kind: 'spline',
    nodeCount: closed ? 6 : 3,
    closed,
    lengthMm,
    stale: false,
    problem: null,
    dropMm: 0,
    fanDeg: null,
    innerCutMm: null,
  });
  const centres = mirrored ? [curve(5, false, 350)] : [curve(3, false, 590), curve(4, false, 582)];
  const lines: LinesView = {
    curves: [curve(0, true, 700), curve(1, true, 1060), curve(2, false, 600), ...centres],
    symmetry: mirrored,
  };
  // Room for the cut lines: 30 mm around each piece and between them, 40 below the hems.
  return {
    pieces: samples.map((s) => s.view),
    lines,
    pattern: { tableMm: mirrored ? [960, 790] : [650, 670], pieces, seams,
      pages: null,
      // The back is a seam with the mirror, a free edge without: never closed all round (N3).
      closedAround: false,
      // Plausible: the side seam, then (with the mirror) the centre back, then the hem; the fabric folded in two.
      fabric: { type: 'need', lengthMm: 1234, foldedMm: 1234, widthMm: 1400 },
      sewing: [
        { kind: 'seam', label: 0, count: 1 },
        // With the mirror the centre back closes the skirt: left open above the hips (D116).
        ...(mirrored ? [{ kind: 'close' as const, label: 1, count: 1, opening: { openMm: 226, totalMm: 226, whole: false, back: true } }] : []),
        { kind: 'hem', label: 0, count: 0 },
      ],
    },
    geometry,
  };
}
