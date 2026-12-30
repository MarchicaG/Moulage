import { readFileSync } from 'node:fs';
import { expect, type Page } from '@playwright/test';
import type { Event, UiUpdate } from '../src/generated';
import { anchors, boot, frames, type Pt } from './helpers';

/**
 * The first garment, as a beginner does it (M5-T04, criterion 2 of the plan): from an empty memory, "Una
 * gonna, ti guido", then only what the strip says, with the real mouse, until the PDF is downloaded. No command is
 * sent to the core and no step is skipped; the test only reads the screen (the strip, the table) and the state the
 * core publishes (the seams, the pages).
 *
 * Where it touches the body (declared, not found by trial): size 44, the views "Davanti", "Sinistra" and "Dietro", points taken
 * from the projected landmarks of the body (`anchors`): the waist at 70% of the way from the centre to the side
 * of the waist, the hips line at a height given as a fraction of the way from the waist to the crotch (HIPS_AT), the
 * side on the thigh with the view "Sinistra", at the depth of the crotch. Each touch is checked afterwards by the facts the strip reads.
 *
 * Counted: ACTIONS = clicks, taps, drags (a move of the pointer that only lets the chip appear counts, as a user
 * does it); PHRASES = different sentences the strip showed and that were read.
 */
export const SIZE = 44;
const HIPS_AT = 0.72; // of the way from the waist to the crotch
const HEM_MM = 400;
export const MAX_ACTIONS = 40;
export const MAX_PHRASES = 14;
export const MAX_SECONDS = 60;

interface Hook {
  state(): UiUpdate;
  lastExport(): Event | null;
}

const state = (page: Page): Promise<UiUpdate> => page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.state());


let actions = 0;
let phrases = new Set<string>();

async function read(page: Page): Promise<string> {
  const text = (await page.getByTestId('guide-text').textContent()) ?? '';
  phrases.add(text);
  return text;
}

async function click(page: Page, testid: string): Promise<void> {
  actions++;
  await page.getByTestId(testid).click();
  await frames(page, 2);
}

/**
 * Moves the mouse onto the body at the first of `candidates` where the core names `ref` under it (a person sees
 * the lit line and moves until the chip shows; that is one action here), then takes the chip "Ricalca ...".
 */
async function trace(page: Page, candidates: Pt[], ref: string): Promise<void> {
  actions++;
  let found = false;
  for (const p of candidates) {
    await page.mouse.move(p.x, p.y);
    await frames(page, 3);
    if ((await state(page)).interaction?.referenceUnderPointer === ref) {
      found = true;
      break;
    }
  }
  expect(found, `${ref} under the pointer`).toBe(true);
  await click(page, 'trace-chip');
}

const projected = async (page: Page): Promise<Record<string, Pt>> => anchors(page);

/** What the walk counted and found, for the test to judge. */
export interface Walk {
  actions: number;
  phrases: number;
  seconds: number;
  pdfPages: number;
  errors: string[];
}

/**
 * Walks the whole path. `shot(name)` is called at the end of every step of the strip (screenshots).
 * Nothing is judged here but what a step needs to go on; the budgets are judged by the caller.
 */
export async function walkFirstGarment(page: Page, shot: (name: string) => Promise<void> = async () => {}, size: number = SIZE, lang: 'it' | 'en' = 'it'): Promise<Walk> {
  // In English the walk checks the facts of each step, not the sentences: only that there is one.
  const says = (text: string, italian: RegExp) => (lang === 'it' ? expect(text).toMatch(italian) : expect(text).not.toBe(''));
  actions = 0;
  phrases = new Set();
  const t0 = Date.now();
  let n = 0;
  const snap = (label: string) => shot(`guida-${String(++n).padStart(2, '0')}-${label}`);
  const errors = await boot(page, 'e2e=1');

  // First start: the three choices.
  await expect(page.getByTestId('guide-pills')).toBeVisible();
  await snap('inizio');
  await click(page, 'guide-start');
  says(await read(page), /^1 di 11 · Scegli la tua taglia/);
  await snap('passo-1');
  await click(page, `size-${size}`);
  await expect.poll(async () => (await state(page)).avatar?.size ?? null).toBe(size);

  // 1 -> Linee.
  await expect(page.getByTestId('mode-lines')).toHaveAttribute('data-guide', 'true');
  await click(page, 'mode-lines');
  says(await read(page), /^2 di 11 · Tocca la vita/);
  await snap('passo-2');
  const a = await projected(page);
  const waistY = a.waistFront!.y;
  const waist = { x: a.waistFront!.x + (a.waistSideL!.x - a.waistFront!.x) * 0.7, y: waistY };
  await trace(page, [waist], 'waist');
  says(await read(page), /^3 di 11 · Tocca la linea dei fianchi/);
  await snap('passo-3');
  const hipsY = waistY + (a.crotch!.y - waistY) * HIPS_AT;
  await trace(page, [-0.02, 0, 0.02, -0.04, 0.04].map((k) => ({ x: waist.x, y: hipsY + k * (a.crotch!.y - waistY) })), 'hips');
  says(await read(page), /^4 di 11 · Scegli Sinistra/);
  await snap('passo-4');
  // Seen from the left the line runs down the thigh, below the crotch: from the front it is on the edge of the body.
  await click(page, 'view-left');
  await frames(page, 6);
  const s = await projected(page);
  const thigh = s.crotch!.y + (s.crotch!.y - s.waistSideL!.y) * 0.4;
  await trace(page, [0, -3, 3, -6, 6].map((dx) => ({ x: s.crotch!.x + dx, y: thigh })), 'sideL');
  says(await read(page), /^5 di 11 · Tocca Pezzi/);
  await snap('passo-5');

  // Pezzi: front, then the back with the view "Dietro".
  await click(page, 'mode-pieces');
  says(await read(page), /^5 di 11 · Scegli Davanti/);
  await snap('passo-5');
  await click(page, 'view-front');
  await frames(page, 6);
  const f = await projected(page);
  const mid = (y0: number, y1: number) => (y0 + y1) / 2;
  const hipsF = f.waistFront!.y + (f.crotch!.y - f.waistFront!.y) * HIPS_AT;
  await tapBody(page, { x: f.waistFront!.x + (f.waistSideL!.x - f.waistFront!.x) * 0.5, y: mid(f.waistFront!.y, hipsF) });
  await expect.poll(async () => (await state(page)).guide?.pieces).toBe(1);
  says(await read(page), /^6 di 11 · /);
  await snap('passo-6');
  await click(page, 'view-back');
  await frames(page, 6);
  const b = await projected(page);
  const hipsB = b.waistBack!.y + (b.crotch!.y - b.waistBack!.y) * HIPS_AT;
  await tapBody(page, { x: b.waistBack!.x + (b.waistSideR!.x - b.waistBack!.x) * 0.5, y: mid(b.waistBack!.y, hipsB) });
  await expect.poll(async () => (await state(page)).guide?.pieces).toBe(2);

  // Cartamodello: the hem, the centre back, the PDF.
  says(await read(page), /^7 di 11 · Tocca Cartamodello/);
  await snap('passo-7');
  await click(page, 'mode-pattern');
  says(await read(page), /^7 di 11 · Sul cartamodello, trascina/);
  await snap('passo-7');
  await expect.poll(async () => ((await state(page)).pattern?.pieces ?? []).filter((p) => !p.stale && p.outline.count > 2).length, { timeout: 30_000 }).toBe(2);
  const handles = page.locator('[data-testid^="hem-handle-"]');
  await expect(handles.first()).toHaveAttribute('data-guide', 'true');
  const handle = (await handles.first().boundingBox())!;
  const from = { x: handle.x + handle.width / 2, y: handle.y + handle.height / 2 };
  actions++;
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  let y = from.y;
  // The user drags down until the readout beside the finger says about +400 mm (to the knee).
  const dropped = async () => Math.max(0, ...((await state(page)).lines?.curves.map((c) => c.dropMm) ?? []));
  for (let i = 0; i < 400 && (await dropped()) < HEM_MM; i++) {
    y += 3;
    await page.mouse.move(from.x, y);
    await frames(page, 1);
  }
  await page.mouse.up();
  await frames(page, 4);
  expect((await state(page)).guide?.hemDropped).toBe(true);
  const text8 = await read(page);
  says(text8, /^8 di 11 · /);
  await snap('passo-8');

  // Centre back: the edge marked "piega" of the Pezzo 2.
  const secondId = (await state(page)).pieces!.pieces[1]!.id; // the second made, shown as "Pezzo 2"
  if (lang === 'it') await expect(page.getByText('Pezzo 2', { exact: true })).toBeVisible();
  const back = (await state(page)).pattern!.pieces.find((p) => p.id === secondId)!;
  expect(back, 'the piece called Pezzo 2').toBeDefined();
  const foldIndex = back.edges.findIndex((e) => e.kind === 'fold');
  expect(foldIndex, 'an edge on the fold in the Pezzo 2').toBeGreaterThanOrEqual(0);
  if (lang === 'it') await expect(page.getByTestId(`fold-label-${back.id}`)).toHaveText('piega');
  const edge = (await page.getByTestId(`edge-${back.id}-${foldIndex}`).boundingBox())!;
  actions++;
  await page.mouse.click(edge.x + edge.width / 2, edge.y + edge.height / 2);
  await frames(page, 3);
  await click(page, 'centre-seam');
  await expect.poll(async () => (await state(page)).guide?.centreSeams).toBe(1);
  says(await read(page), /^9 di 11 · Sullo stesso bordo del Pezzo 2 accendi Cerniera/);
  await snap('passo-9');
  // The edge is still selected: its switch is on screen.
  await click(page, 'zip-switch');
  await expect.poll(async () => (await state(page)).pattern?.closures?.map((c) => [c.place, c.problem]) ?? []).toEqual([['centreBack', null]]);
  says(await read(page), /^10 di 11 · Tocca la vita, il bordo in alto/);
  await snap('passo-10');
  const front = (await state(page)).pattern!.pieces.find((p) => p.id !== secondId)!;
  const waistEdge = (await page.getByTestId(`edge-${front.id}-${front.edges.findIndex((e) => e.kind === 'free' && !e.hem)}`).boundingBox())!;
  actions++;
  await page.mouse.click(waistEdge.x + waistEdge.width / 2, waistEdge.y + waistEdge.height / 2);
  await frames(page, 3);
  await click(page, 'band-switch');
  await expect.poll(async () => (await state(page)).pattern?.bands?.map((b) => b.problem) ?? []).toEqual([null]);
  says(await read(page), /^11 di 11 · Tocca Stampa/);
  await snap('passo-11');

  // The PDF.
  await click(page, 'print-open');
  await click(page, 'print-paper-a4');
  await expect.poll(async () => (await state(page)).pattern?.pages?.sheets.length ?? 0, { timeout: 30_000 }).toBeGreaterThan(0);
  const pages = (await state(page)).pattern!.pages!;
  expect(pages.blocked).toBeNull();
  expect(pages.warnings.filter((w) => w.type !== 'snug' && w.type !== 'loose')).toEqual([]);
  // Never a warning on the panel; a note only where the core says one (the golden: "aderente" at 38 and from 46).
  await expect(page.getByTestId('print-warnings')).toHaveCount(0);
  if (size === SIZE) await expect(page.getByTestId('print-notes')).toHaveCount(0);
  else {
    // The panel and the guide agree: the same fact (`printable`, no warning), the note says it is fine for a close fit.
    expect((await state(page)).guide?.printable).toBe(true);
    await expect(page.getByTestId('print-notes')).toBeVisible();
    if (lang === 'it') {
      await expect(page.getByTestId('print-notes')).toContainText('veste aderente');
      await expect(page.getByTestId('print-notes')).toContainText('Va bene per un capo attillato');
    }
  }
  const [download] = await Promise.all([page.waitForEvent('download'), click(page, 'print-download')]);
  const path = await download.path();
  const bytes = readFileSync(path);
  const text = bytes.toString('latin1');
  expect(text.startsWith('%PDF-')).toBe(true);
  const count = (text.match(/\/Type \/Page[\n ]/g) ?? []).length;
  const event = await page.evaluate(() => (window as unknown as { __mouE2E: Hook }).__mouE2E.lastExport());
  expect(event?.type).toBe('exportReady');
  if (event?.type === 'exportReady') {
    expect(event.size).toBe(size);
    // Only notes may come with the PDF (the table says "aderente" at some sizes), never a warning.
    expect(event.warnings.filter((w) => w.type !== 'snug' && w.type !== 'loose')).toEqual([]);
    expect(count).toBe(event.pages);
  }
  // A4 sheets of the skirt at 44 with a hem of about +400: between 10 and 20 (the golden gives 14 at +400).
  expect(pages.sheets.length).toBeGreaterThanOrEqual(10);
  expect(pages.sheets.length).toBeLessThanOrEqual(20);
  expect(count).toBeGreaterThan(pages.sheets.length - 1);

  // The seams as the core publishes them: corresponding sides within 1 mm.
  const seams = (await state(page)).pattern!.seams.filter((s) => s.kind === 'join');
  expect(seams.length).toBe(2);
  for (const s of seams) expect(Math.abs(s.sewnMm[0] - s.sewnMm[1]), `seam ${s.label}`).toBeLessThanOrEqual(1);

  // The end of the guide.
  await expect(page.getByTestId('guide-strip')).toHaveAttribute('data-step', 'done');
  const last = await read(page);
  says(last, /^Hai fatto la tua prima gonna in \d+ minut/);
  // The note the golden file records for this size (`note: snug` at 38 and from 46): the last sentence says the
  // verdict of the table, with its number and its advice (the guide and the table agree).
  const snug = ((await state(page)).pattern?.pieces ?? []).some((p) => p.issue === 'snug');
  expect(snug, `the note "aderente" at ${size}`).toBe(size !== SIZE);
  if (snug) says(last, /La gonna veste aderente: tira del \d+% sul punto più tirato\. Va bene per un capo aderente; per più comodità aggiungi una pince o dell'agio\.$/);
  else expect(last).not.toMatch(/aderente/);
  await snap('fine');

  return { actions, phrases: phrases.size, seconds: (Date.now() - t0) / 1000, pdfPages: count, errors };
}

/** A tap with the mouse on the body. */
async function tapBody(page: Page, p: Pt): Promise<void> {
  actions++;
  await page.mouse.click(p.x, p.y);
  await frames(page, 4);
}