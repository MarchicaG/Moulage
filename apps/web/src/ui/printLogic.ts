import type { CoreClient } from '../core/client';
import { pdfFileName } from '../core/download';
import { savePdf } from './fileSession';
import type { Event, NotPrintable, PagesView, Paper, PieceView, PrintWarning, SizesRefusal, SizesView } from '../generated';
import { strings } from '../strings';
import { pieceLabel } from './piecesLogic';
import { letterOf, mmText, type PiecePath } from './patternLogic';
import { clientGestureLocked } from './gestureLock';

/** The sizes the PDF carries, ascending: the one of the garment, always, and the others chosen. */
export function chosenSizes(current: number | null, extra: readonly number[]): number[] {
  const all = new Set(extra);
  if (current !== null) all.add(current);
  return [...all].sort((a, b) => a - b);
}

/** One tap on a chip adds or takes away that size; the current one never leaves. */
export function toggleExtra(extra: readonly number[], size: number, current: number | null): number[] {
  if (size === current) return [...extra];
  return extra.includes(size) ? extra.filter((s) => s !== size) : [...extra, size].sort((a, b) => a - b);
}

/** Can the size be put on the sheet with those of `chosen`? The check says no for `warn`, `blocked` and `apart`; with no answer yet it is allowed (the export waits for it). */
export function sizeChoosable(sizes: Pick<SizesView, 'checks'> | null, size: number, chosen: readonly number[] = []): boolean {
  const c = sizes?.checks.find((k) => k.size === size);
  return c === undefined || (c.state === 'ok' && apartFrom(sizes, size, chosen) === null);
}

/** The first of `chosen` whose pieces are not those of `size`, so that the two do not print together. */
export function apartFrom(sizes: Pick<SizesView, 'checks'> | null, size: number, chosen: readonly number[]): number | null {
  const apart = sizes?.checks.find((k) => k.size === size)?.apart ?? [];
  return chosen.find((n) => apart.includes(n)) ?? null;
}

/** The sizes tapped that still go on the sheet of the current one, each with those before it. */
export function extrasThatGo(sizes: Pick<SizesView, 'checks'> | null, extra: readonly number[], current: number | null): number[] {
  const own = current === null ? [] : [current];
  return extra.reduce<number[]>((go, n) => (n !== current && sizeChoosable(sizes, n, [...own, ...go]) ? [...go, n] : go), []);
}

/** The sentence for each reason a print of several sizes was refused, with the size. */
export function sizesRefusalText(r: SizesRefusal, pieces: readonly PieceView[]): string {
  const f = strings.print.nested.refusal;
  switch (r.type) {
    case 'unknownSize':
      return f.unknownSize(r.size, '');
    case 'structure':
      return strings.print.nested.structure(r.size, r.with, r.piece === null ? null : pieceLabel(pieces, r.piece), r.goes);
    case 'blocked':
      return f.blocked(r.size, refusalText(r.why, pieces));
    case 'warning':
      return f.warning(r.size, warningLines([r.warning], pieces)[0]?.text ?? '');
    case 'paper':
      return f.paper(0, refusalText(r.why, pieces));
  }
}

/** One sentence for what stops the print: what to do and, where there is one, which piece. */
export function refusalText(print: NotPrintable, pieces: readonly PieceView[]): string {
  const p = 'piece' in print ? pieceLabel(pieces, print.piece) : '';
  if (print.type === 'notOnFold') return strings.print.foldRefusal[print.why](p);
  if (print.type === 'suspended') {
    // The status of the piece tells which: a zone with a hole or going round, or one with parts that are not worn.
    const status = pieces.find((q) => q.id === print.piece)?.status.type;
    if (status === 'notDisk') return strings.print.suspendedNotDisk(p);
    if (status === 'notWearable') return strings.print.suspendedNotWearable(p);
  }
  return strings.print.refusal[print.type](p);
}

/** A warning of the print, as the core listed it, in a sentence and with what to select by touching it. */
export interface WarningLine {
  key: string;
  text: string;
  short: string;
  /** The piece to select (of a seam, its first piece). */
  piece: number;
  note: boolean;
}

/** The sentences of the print warnings, in the order of the core; notes (`snug`, `loose`, `closureShort`) marked as such. */
export function warningLines(warnings: readonly PrintWarning[], pieces: readonly PieceView[]): WarningLine[] {
  return warnings.map((w, k) => {
    const key = `${w.type}-${k}`;
    const { warning, warningShort, note } = strings.print;
    if (w.type === 'seamOff') {
      const [l, mm] = [letterOf(w.label), mmText(w.diffMm)];
      return { key, text: warning.seamOff(l, mm), short: warningShort.seamOff(l, mm), piece: w.pieces[0], note: false };
    }
    const p = pieceLabel(pieces, w.piece);
    if (w.type === 'closureShort') {
      const cm = (mm: number) => Math.floor(mm / 10 + 1e-3);
      return { key, text: note.closureShort(p, cm(w.askedMm), cm(w.openMm)), short: '', piece: w.piece, note: true };
    }
    if (w.type === 'hemNarrow') {
      const cm = [Math.round(w.haveMm / 10), Math.round(w.needMm / 10)] as const;
      return { key, text: warning.hemNarrow(p, ...cm), short: warningShort.hemNarrow(p, ...cm), piece: w.piece, note: false };
    }
    if (w.type === 'edgeOff') return { key, text: warning.edgeOff(p), short: warningShort.edgeOff(p), piece: w.piece, note: false };
    const pct = Math.round(w.pct);
    if (w.type === 'tight') return { key, text: warning.tight(p, pct), short: warningShort.tight(p, pct), piece: w.piece, note: false };
    return { key, text: note[w.type](p, pct), short: '', piece: w.piece, note: true };
  });
}

/** "Servono 6 fogli." for the preview; `''` without one. The sheets shown are those of the garment as it is: with other sizes (`nested`) only the core knows how many the PDF has. */
export function sheetsText(pages: Pick<PagesView, 'sheets' | 'pdf'> | null, nested = false): string {
  if (pages === null) return '';
  if (nested) return pages.pdf === undefined ? strings.print.nested.sheetsLater : strings.print.sheets(pages.pdf.sheets);
  return strings.print.sheets(pages.sheets.length);
}

/** The pages of the whole PDF, and on A0 those of instructions, after the sheets; without the numbers while the core has not counted them. */
export function coverText(pages: Pick<PagesView, 'pdf'>, paper: Paper): string {
  const pdf = pages.pdf;
  const all = pdf === undefined ? null : pdf.sheets + pdf.instructions;
  return paper === 'a4' ? strings.print.a4Cover(all) : strings.print.a0Cover(pdf?.instructions ?? null, all ?? 0);
}

export function readyText(pages: number): string {
  return strings.print.ready(pages);
}

/** The end of a download: "PDF pronto…" without warnings, "PDF scaricato con 2 avvisi: …" with them (notes do not count). */
/** Where the PDF went, after what the bar already said (the pages, the open warnings): the message must not lose them. */
export function withSavedPath(prev: PrintMessage | null, path: string): PrintMessage {
  const where = strings.print.saved(path);
  return prev === null ? { tone: 'ok', text: where } : { tone: prev.tone, text: `${prev.text} ${where}` };
}

/** The desktop shell says where it saved a file: the print bar listens only to a PDF. */
export function isPdfPath(path: string): boolean {
  return path.toLowerCase().endsWith('.pdf');
}

export function savedText(pages: number, warnings: readonly PrintWarning[], pieces: readonly PieceView[]): PrintMessage {
  const open = warningLines(warnings, pieces).filter((w) => !w.note);
  if (open.length === 0) return { tone: 'ok', text: readyText(pages) };
  const text = strings.print.savedWith(open.length, open.map((w) => w.short).join('; '));
  return { tone: 'warn', text };
}

/** What the bar shows under its controls. */
export interface PrintMessage {
  tone: 'ok' | 'warn';
  text: string;
}

type Host = Pick<CoreClient, 'dispatch' | 'getState' | 'beginGesture' | 'onEvent' | 'takeExport'>;

/**
 * The print of the bar, without React: the preview comes on with `open` and off with `close`,
 * `download` asks the core for the PDF and waits for its answer (`exportReady` or the refusal
 * `notPrintable`), which `onMessage` hears. The file name is made here, from the event.
 */
export class PrintController {
  private paper: Paper = 'a4';
  private sizes: readonly number[] = [];
  private waiting: { title: string; sizes: number[] } | null = null;
  private opened = false;
  private readonly off: () => void;

  constructor(
    private readonly client: Host,
    private readonly onMessage: (m: PrintMessage | null) => void,
    private readonly save: (bytes: Uint8Array, name: string) => void = (b, n) => void savePdf(b, n),
  ) {
    this.off = client.onEvent((e) => this.onEvent(e));
  }

  get isOpen(): boolean {
    return this.opened;
  }

  /** Turns the preview on for `paper` (also to change the paper). Not during a gesture. */
  open(paper: Paper): boolean {
    if (clientGestureLocked(this.client)) return false;
    this.opened = true;
    this.paper = paper;
    this.onMessage(null);
    this.preview();
    return true;
  }

  /** The sizes the PDF will have: the core counts its pages with them. */
  count(sizes: readonly number[]): void {
    const several = sizes.length > 1 ? sizes : [];
    if (several.join() === this.sizes.join()) return;
    this.sizes = [...several];
    if (this.opened) this.preview();
  }

  private preview(): void {
    const { paper, sizes } = this;
    this.client.dispatch(sizes.length === 0 ? { type: 'previewPrint', paper } : { type: 'previewPrint', paper, sizes: [...sizes] });
  }

  /** Turns the preview off; the table goes back as it was. */
  close(): void {
    if (!this.opened) return;
    this.opened = false;
    this.waiting = null;
    this.onMessage(null);
    if (this.client.getState()?.interaction.mode === 'pattern') this.client.dispatch({ type: 'previewPrint', paper: null });
  }

  /** Asks for the PDF with the name of the garment (`''` for none). Not during a gesture. */
  download(title: string, sizes: readonly number[] = []): boolean {
    if (clientGestureLocked(this.client)) return false;
    const clean = title.trim();
    const several = sizes.length > 1;
    this.waiting = { title: clean, sizes: several ? [...sizes] : [] };
    this.client.dispatch(
      several
        ? { type: 'exportPdf', paper: this.paper, title: clean === '' ? null : clean, sizes: [...sizes] }
        : { type: 'exportPdf', paper: this.paper, title: clean === '' ? null : clean },
    );
    // The core waits for the check of the sizes before it writes: say so.
    if (several && (this.client.getState()?.sizes?.checks.length ?? 0) < 9) this.onMessage({ tone: 'ok', text: strings.print.nested.waiting });
    return true;
  }

  dispose(): void {
    this.off();
  }

  private onEvent(e: Event): void {
    if (this.waiting === null) return;
    if (e.type === 'exportReady') {
      const { title } = this.waiting;
      this.waiting = null;
      const bytes = this.client.takeExport();
      this.save(bytes, pdfFileName(title, e.size, e.paper, e.sizes));
      this.onMessage(savedText(e.pages, e.warnings, this.client.getState()?.pieces.pieces ?? []));
    } else if (e.type === 'commandRejected') {
      this.waiting = null;
      if (e.reason === 'sizesNotPrintable' && e.sizes !== undefined) {
        this.onMessage({ tone: 'warn', text: sizesRefusalText(e.sizes, this.client.getState()?.pieces.pieces ?? []) });
      } else if (e.reason === 'notPrintable' && e.print !== undefined) {
        const pieces = this.client.getState()?.pieces.pieces ?? [];
        this.onMessage({ tone: 'warn', text: refusalText(e.print, pieces) });
        if ('piece' in e.print) this.client.dispatch({ type: 'selectPiece', id: e.print.piece });
      }
    }
  }
}

/** One sheet of the grid on the table: printed ones are solid, the blank ones of the grid are faint. */
export interface SheetCell {
  key: string;
  /** "A1": the row as a letter, the column from 1. */
  label: string;
  minMm: readonly [number, number];
  maxMm: readonly [number, number];
  printed: boolean;
}

/** `true` when the preview has a layout to draw (the pieces are placed on sheets). */
export function hasSheets(pages: PagesView | null): pages is PagesView {
  return pages !== null && pages.sheets.length > 0 && pages.sizeMm[0] > 0 && pages.sizeMm[1] > 0;
}

/**
 * The whole grid, blank sheets included. The step between sheets comes from the grid itself:
 * what it covers minus one sheet, shared out among the gaps (A4 sheets overlap, A0 sheets do not).
 */
export function sheetCells(pages: PagesView): SheetCell[] {
  const first = pages.sheets[0];
  if (first === undefined) return [];
  const w = first.maxMm[0] - first.minMm[0];
  const h = first.maxMm[1] - first.minMm[1];
  const stepX = pages.cols > 1 ? (pages.sizeMm[0] - w) / (pages.cols - 1) : w;
  const stepY = pages.rows > 1 ? (pages.sizeMm[1] - h) / (pages.rows - 1) : h;
  const printed = new Set(pages.sheets.map((s) => `${s.row}:${s.col}`));
  const cells: SheetCell[] = [];
  for (let row = 0; row < pages.rows; row++) {
    for (let col = 0; col < pages.cols; col++) {
      const min: [number, number] = [col * stepX, row * stepY];
      const key = `${row}:${col}`;
      cells.push({
        key,
        label: `${letterOf(row)}${col + 1}`,
        minMm: min,
        maxMm: [min[0] + w, min[1] + h],
        printed: printed.has(key),
      });
    }
  }
  return cells;
}

/**
 * The pieces where the sheets have them (`pages.pieces[]`); the same paths, so the memo of the geometry still holds.
 * A piece that lies turned a quarter (`turned`, A0) keeps its path data in its own frame, which
 * `PatternPiece` turns with SVG `rotate(90)`: (x, y) goes to (-y, x), clockwise. What the rest of the table
 * places by `atMm + p` (the name, the grain, the middle of the edges) is turned here, to the same place.
 */
export function placeOnSheets(paths: readonly PiecePath[], pages: PagesView): PiecePath[] {
  const at = new Map(pages.pieces.map((p) => [p.id, p] as const));
  return paths.map((p) => {
    const to = at.get(p.id);
    if (to === undefined) return p;
    if (!to.turned) return { ...p, atMm: to.atMm };
    return {
      ...p,
      atMm: to.atMm,
      turned: true,
      centre: quarter(p.centre),
      sizeMm: [p.sizeMm[1], p.sizeMm[0]],
      nameAt: quarter(p.nameAt),
      grain: p.grain === null ? null : { ...p.grain, from: quarter(p.grain.from), to: quarter(p.grain.to) },
      edges: p.edges.map((e) => ({ ...e, mid: quarter(e.mid), inward: quarter(e.inward) })),
    };
  });
}

/** A point or a vector of the frame of a piece as the quarter turn of the sheets puts it: `(x, y)` to `(-y, x)`. */
function quarter(v: readonly [number, number]): [number, number] {
  return [-v[1], v[0]];
}

/** Selects an edge of a piece on the table: the same tap the table sends (`down` and `up` together), for a refusal that points at an edge. */
export function selectEdge(client: Pick<CoreClient, 'dispatch' | 'beginGesture'>, piece: number, curve: number): void {
  const gesture = client.beginGesture();
  const target = { type: 'edge', piece, curve } as const;
  client.dispatch({ type: 'patternPointer', phase: 'down', gesture, atMm: [0, 0], target });
  client.dispatch({ type: 'patternPointer', phase: 'up', gesture, atMm: [0, 0], target });
}
