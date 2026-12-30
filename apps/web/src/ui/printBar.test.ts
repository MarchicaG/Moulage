import { describe, expect, it } from 'vitest';
import { FakeClient, sampleTable } from '../core/fakeClient';
import { pdfFileName } from '../core/download';
import type { PagesView } from '../generated';
import { toastText } from './linesLogic';
import type { PiecePath } from './patternLogic';
import { coverText, hasSheets, isPdfPath, placeOnSheets, PrintController, readyText, refusalText, savedText, withSavedPath, sheetCells, sheetsText, warningLines, type PrintMessage } from './printLogic';

function setup() {
  const client = new FakeClient();
  client.showSampleTable();
  client.setAvatar({ size: 44 });
  client.dispatch({ type: 'setMode', mode: 'pattern' });
  const messages: (PrintMessage | null)[] = [];
  const saved: { bytes: Uint8Array; name: string }[] = [];
  const controller = new PrintController(client, (m) => messages.push(m), (bytes, name) => saved.push({ bytes, name }));
  return { client, controller, messages, saved };
}

describe('print bar', () => {
  it('turns the preview on with the paper and off again', () => {
    const { client, controller } = setup();
    expect(controller.open('a4')).toBe(true);
    expect(client.getState()?.pattern.pages?.paper).toBe('a4');
    expect(controller.open('a0')).toBe(true);
    expect(client.getState()?.pattern.pages?.paper).toBe('a0');
    controller.close();
    expect(client.getState()?.pattern.pages).toBeNull();
    expect(controller.isOpen).toBe(false);
  });

  it('says how many sheets the preview needs', () => {
    const { client, controller } = setup();
    controller.open('a4');
    const pages = client.getState()?.pattern.pages ?? null;
    expect(hasSheets(pages)).toBe(true);
    expect(sheetsText(pages)).toBe(`Servono ${pages?.sheets.length} fogli.`);
    expect(sheetsText({ sheets: [pages!.sheets[0]!] })).toBe('Serve 1 foglio.');
    expect(sheetsText(null)).toBe('');
  });

  it('says the pages of the whole PDF before it is made', () => {
    const { client, controller, messages } = setup();
    controller.open('a4');
    const pages = client.getState()!.pattern.pages!;
    const all = pages.pdf!.sheets + pages.pdf!.instructions;
    expect(coverText(pages, 'a4')).toBe(`Con le istruzioni, ${all} pagine.`);
    controller.download('');
    expect(messages.at(-1)?.text).toContain(`PDF pronto: ${all} pagine.`);
    // Several sizes: the sheets on the table are of one, those of the PDF are said once counted.
    expect(sheetsText({ sheets: pages.sheets, pdf: { sheets: 9, instructions: 3 } }, true)).toBe('Servono 9 fogli.');
    expect(sheetsText({ sheets: pages.sheets }, true)).toBe('I fogli si contano quando le taglie sono verificate.');
  });

  it('asks the core to count the pages with the sizes chosen, once for each choice', () => {
    const { client, controller } = setup();
    const sent: unknown[] = [];
    const dispatch = client.dispatch.bind(client);
    client.dispatch = (c) => {
      sent.push(c);
      dispatch(c);
    };
    controller.count([42, 44]);
    expect(sent).toEqual([]);
    controller.open('a0');
    controller.count([42, 44]);
    controller.count([44]);
    expect(sent).toEqual([
      { type: 'previewPrint', paper: 'a0', sizes: [42, 44] },
      { type: 'previewPrint', paper: 'a0' },
    ]);
  });

  it('downloads the PDF with the name of the garment and the size', () => {
    const { client, controller, messages, saved } = setup();
    controller.open('a4');
    expect(controller.download('  Corpetto Più ')).toBe(true);
    expect(saved).toHaveLength(1);
    expect(saved[0]?.name).toBe('corpetto-piu-44-a4.pdf');
    expect(new TextDecoder().decode(saved[0]?.bytes.slice(0, 5))).toBe('%PDF-');
    const last = messages.at(-1);
    expect(last?.tone).toBe('ok');
    expect(last?.text).toMatch(/^PDF pronto: \d+ pagine\. Stampa al 100%, senza adattare alla pagina, e misura il quadrato di prova\.$/);
    expect(client.takeExport()).toHaveLength(0); // taken once
  });

  it('names the file after no garment and no size', () => {
    expect(pdfFileName('', 44, 'a4')).toBe('cartamodello-44-a4.pdf');
    expect(pdfFileName(null, null, 'a0')).toBe('cartamodello-su-misura-a0.pdf');
    expect(pdfFileName('Gonna  a ruota!', 38, 'a0')).toBe('gonna-a-ruota-38-a0.pdf');
  });

  it('says why it cannot print, and selects the piece', () => {
    const { client, controller, messages, saved } = setup();
    controller.open('a0');
    // An empty table is refused: a second client, with no pieces.
    const empty = new FakeClient();
    empty.dispatch({ type: 'setMode', mode: 'pattern' });
    const m2: (PrintMessage | null)[] = [];
    const c2 = new PrintController(empty, (m) => m2.push(m), () => undefined);
    c2.open('a4');
    c2.download('');
    expect(m2.at(-1)).toEqual({ tone: 'warn', text: 'Non c’è ancora nessun pezzo: crea un pezzo in Pezzi.' });
    expect(saved).toHaveLength(0);
    expect(messages.at(-1)).toBeNull();
    expect(client.getState()?.interaction.selection).toBeNull();
  });

  it('has a sentence for every reason, with the name of the piece', () => {
    const pieces = [{ id: 3, name: 'Davanti', copies: 'one', cut: 'one', color: 0, status: { type: 'ok' }, areaMm2: 0 }] as const;
    const ps = [...pieces];
    expect(refusalText({ type: 'overlap', piece: 3 }, ps)).toBe(
      'Davanti ha due parti una sull’altra: sposta una pince o dividi il pezzo con una linea prima di stampare.',
    );
    expect(refusalText({ type: 'tooLarge', piece: 3 }, ps)).toBe('Davanti non entra in un foglio A0: scegli A4 da unire.');
    expect(refusalText({ type: 'noPieces' }, ps)).toBe('Non c’è ancora nessun pezzo: crea un pezzo in Pezzi.');
    for (const type of ['suspended', 'flipped', 'notFlattened', 'cutCrossing', 'cutPinched'] as const) {
      expect(refusalText({ type, piece: 3 }, ps)).toContain('Davanti');
    }
    expect(refusalText({ type: 'tooManyPages' }, ps)).toContain('troppi fogli');
    expect(readyText(7)).toContain('7 pagine');
  });

  it('says what to do about a hem that does not fit, naming the piece', () => {
    const ps = [{ id: 3, name: 'Dietro', copies: 'one', cut: 'one', color: 0, status: { type: 'ok' }, areaMm2: 0 }] as never;
    expect(refusalText({ type: 'hemRefused', curve: 1, piece: 3 }, ps)).toBe(
      'L’orlo allungato non entra in Dietro: accorcialo trascinando la maniglia, o allarga il pezzo, prima di stampare.',
    );
  });

  it('tells a piece with a hole from one with parts that are not worn', () => {
    const mk = (type: 'notDisk' | 'notWearable') => [{ id: 3, name: 'Telo', copies: 'one', color: 0, status: { type }, areaMm2: 0 }] as never;
    expect(refusalText({ type: 'suspended', piece: 3 }, mk('notDisk'))).toContain('dal bordo alla zona interna');
    expect(refusalText({ type: 'suspended', piece: 3 }, mk('notDisk'))).not.toContain('chiudilo');
    expect(refusalText({ type: 'suspended', piece: 3 }, mk('notWearable'))).toContain('non si vestono');
  });

  it('writes the warnings in plain sentences, the notes apart', () => {
    const ps = [
      { id: 1, name: 'Davanti', copies: 'one', cut: 'one', color: 0, status: { type: 'ok' }, areaMm2: 0 },
      { id: 2, name: 'Dietro', copies: 'one', cut: 'one', color: 0, status: { type: 'ok' }, areaMm2: 0 },
    ] as never;
    const lines = warningLines(
      [
        { type: 'tight', piece: 1, pct: 17.9 },
        { type: 'edgeOff', piece: 2 },
        { type: 'seamOff', label: 2, pieces: [2, 1], diffMm: 3.2 },
        { type: 'hemNarrow', curve: 4, piece: 2, needMm: 980, haveMm: 517.4 },
        { type: 'snug', piece: 1, pct: 6 },
        { type: 'loose', piece: 2, pct: 8 },
        { type: 'closureShort', curve: 4, piece: 2, askedMm: 220, openMm: 189.9 },
      ],
      ps,
    );
    expect(lines.map((l) => l.text)).toEqual([
      'Davanti tira del 18% nel punto segnato in rosso sul corpo: lì il capo stringerà. In Linee, traccia una pince da quel punto a un bordo del pezzo.',
      'Un bordo di Dietro non ha la lunghezza della linea sul corpo. Sposta la linea o aggiungi una pince.',
      'La cucitura C non torna: i due bordi differiscono di 3,2 mm. Sposta la linea o aggiungi una pince.',
      'L’orlo di Dietro è troppo stretto per il corpo che copre: il capo gira 52 cm dove il corpo ne misura 98. Accorcialo o allarga il capo.',
      expect.stringContaining('Davanti veste aderente'),
      'Dietro abbonda (8% in più): va bene per una tela.',
      'La cerniera di 22 cm non sta tutta nella cucitura su Dietro: a questa taglia ne serve una di 18 cm.',
    ]);
    expect(lines.map((l) => [l.piece, l.note])).toEqual([[1, false], [2, false], [2, false], [2, false], [1, true], [2, true], [2, true]]);
    expect(savedText(5, [{ type: 'snug', piece: 1, pct: 6 }], ps).tone).toBe('ok');
    expect(savedText(5, [], ps).text).toBe(readyText(5));
    expect(
      savedText(5, [{ type: 'tight', piece: 1, pct: 18 }, { type: 'seamOff', label: 0, pieces: [1, 2], diffMm: 12 }, { type: 'loose', piece: 2, pct: 5 }], ps),
    ).toMatchObject({ tone: 'warn', text: expect.stringContaining('PDF scaricato con 2 avvisi: Davanti tira del 18%; cucitura A diversa di 12 mm.') });
  });

  it('closes a download with warnings by listing them', () => {
    const { client, controller, messages } = setup();
    controller.open('a4');
    const state = client.getState()!;
    client.setPattern({ ...state.pattern, pieces: state.pattern.pieces.map((p, i) => (i === 0 ? { ...p, issue: 'tight' as const, tightPct: 18 } : p)) } as never, sampleTable().geometry);
    controller.download('');
    expect(messages.at(-1)?.tone).toBe('warn');
    expect(messages.at(-1)?.text).toMatch(/^PDF scaricato con 1 avviso: .* tira del 18%\./);
  });

  it('does not repeat the refusal as a toast', () => {
    expect(toastText({ type: 'commandRejected', reason: 'notPrintable', detail: '', print: { type: 'noPieces' } })).toBeNull();
  });

  it('holds still during a gesture', () => {
    const { client, controller } = setup();
    client.dispatch({ type: 'pointer', phase: 'down', device: 'mouse', role: 'primary', x: 1, y: 1, gesture: client.beginGesture() } as never);
    expect(client.getState()?.interaction.gestureActive).toBe(true);
    expect(controller.open('a4')).toBe(false);
    expect(controller.download('x')).toBe(false);
    expect(client.getState()?.pattern.pages).toBeNull();
  });

  it('lays the whole grid of the sheets out, blank ones included', () => {
    const pages: PagesView = {
      paper: 'a4',
      sizeMm: [378, 552],
      rows: 2,
      cols: 2,
      sheets: [
        { row: 0, col: 0, minMm: [0, 0], maxMm: [194, 281] },
        { row: 1, col: 1, minMm: [184, 271], maxMm: [378, 552] },
      ],
      pieces: [],
      blocked: null,
      warnings: [],
    };
    const cells = sheetCells(pages);
    expect(cells.map((c) => c.label)).toEqual(['A1', 'A2', 'B1', 'B2']);
    expect(cells.map((c) => c.printed)).toEqual([true, false, false, true]);
    expect(cells[1]?.minMm).toEqual([184, 0]);
    // As the core writes them: the row 27 is AA.
    expect(sheetCells({ ...pages, rows: 28, cols: 1 }).map((c) => c.label).slice(25)).toEqual(['Z1', 'AA1', 'AB1']);
  });
});

describe('pieces turned on the sheets', () => {
  const path: PiecePath = {
    id: 7,
    atMm: [0, 0],
    stale: false,
    issue: null,
    tightPct: 0,
    loosePct: 0,
    outlineD: '',
    edges: [{ index: 0, curve: 0, kind: 'free', d: '', lenMm: 0, allowanceMm: 0, dropMm: 0, mid: [10, 20], inward: [0, 1], hem: false, spread: 1, turnDeg: 0, gather: null, asked: null, gathered: false, wheelDeg: 0, openable: true, ends: { first: [0, 0], firstOut: [0, 0], last: [0, 0], lastOut: [0, 0] }, wavePts: null }],
    centre: [30, 50],
    sizeMm: [60, 100],
    nameAt: [30, 40],
    cutD: '',
    notchD: '',
    grain: { d: '', from: [5, 90], to: [5, 10], lenMm: 80 },
    copies: 'one',
    hem: null,
    refused: null,
    unfoldedD: '',
    fold: null,
  };
  const pages = (turned: boolean): PagesView => ({
    paper: 'a0',
    sizeMm: [821, 1169],
    rows: 1,
    cols: 1,
    sheets: [],
    pieces: [{ id: 7, atMm: [100, 200], turned }],
    blocked: null,
    warnings: [],
  });

  it('leaves a piece that is not turned as it is, moved', () => {
    const [placed] = placeOnSheets([path], pages(false));
    expect(placed?.atMm).toEqual([100, 200]);
    expect(placed?.turned).toBeUndefined();
    expect(placed?.centre).toEqual([30, 50]);
  });

  it('turns a quarter, clockwise: (x, y) goes to (-y, x), the grain with the piece', () => {
    const [placed] = placeOnSheets([path], pages(true));
    expect(placed?.turned).toBe(true);
    expect(placed?.centre).toEqual([-50, 30]);
    expect(placed?.sizeMm).toEqual([100, 60]);
    expect(placed?.nameAt).toEqual([-40, 30]);
    expect(placed?.grain?.from).toEqual([-90, 5]);
    expect(placed?.grain?.to).toEqual([-10, 5]);
    expect(placed?.edges[0]?.mid).toEqual([-20, 10]);
    expect(placed?.edges[0]?.inward).toEqual([-1, 0]);
    // The grain was upright; now it lies along the sheet.
    const g = placed?.grain;
    expect(g === null || g === undefined ? 0 : Math.abs(g.to[1] - g.from[1])).toBe(0);
  });
});

describe('the saved messages tell the two apart', () => {
  it('a path is a PDF only when it ends in .pdf', () => {
    const isPdf = isPdfPath;
    expect(isPdf('/x/gonna-44-a4.pdf')).toBe(true);
    expect(isPdf('/x/gonna.mou.json')).toBe(false);
  });
});

describe('withSavedPath', () => {
  it('keeps the pages and the warnings the bar already said, and adds where the file went', () => {
    const m = withSavedPath({ tone: 'warn', text: 'PDF scaricato con 1 avviso: x.' }, '/tmp/a.pdf');
    expect(m.tone).toBe('warn');
    expect(m.text).toBe('PDF scaricato con 1 avviso: x. Salvato in /tmp/a.pdf');
    expect(withSavedPath({ tone: 'ok', text: readyText(3) }, '/tmp/a.pdf').text).toMatch(/^PDF pronto: 3 pagine\..*Salvato in \/tmp\/a\.pdf$/);
    expect(withSavedPath(null, '/tmp/a.pdf')).toEqual({ tone: 'ok', text: 'Salvato in /tmp/a.pdf' });
  });
});
