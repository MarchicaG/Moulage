import { CENTRE_BACK, type ButtonsNote, type EntryPlace, type EntryView, type PatternView, type SpareOpening } from '../generated';
import { strings } from '../strings';

/**
 * "Ci si entra?" in words (M8-T07). The core decides whether the garment can be put on, where it is
 * tight and what to open (`PatternView.entry`); here is only which sentence of `strings.entry` says it, the
 * same as on the cover of the PDF (`mou-io/src/pdf/entry.rs`). It is advice: the garment prints all the same.
 */

/** The button beside the sentence: one `setZip` on `curve`; the core puts the zip on all its lines. */
export interface EntryAction {
  curve: number;
  text: string;
  title: string;
}

export interface EntryLine {
  tone: 'ok' | 'info' | 'warn';
  text: string;
  action: EntryAction | null;
  /** With a "no", `text` in two: what the bar says first, in place of "ready", and what stays under it. */
  first?: { head: string; rest: string };
}

const cm = (mm: number): string => String(Math.round(mm / 10));
/** Whole centimetres that are enough for `mm`, as on the cover (`whole_cm` in the core). */
const wholeCm = (mm: number): string => String(Math.ceil(mm / 10 - 1e-6));

function measure(entry: EntryView, at: EntryPlace): string {
  const say = entry.shoulders && entry.verdict !== 'no' ? strings.entry.shoulders : strings.entry.measure;
  return say(at, cm(entry.haveMm), cm(entry.needMm));
}

/** "Just": how it passes, by the numbers as they are read; the same on the cover (`just_text` in `mou-io`). */
function justText(entry: EntryView, at: EntryPlace): string {
  const { just, past, shoulders } = strings.entry;
  const [have, need] = [cm(entry.haveMm), cm(entry.needMm)];
  const how = Number(have) >= Number(need) ? just.room : entry.shoulders ? just.arms : just.effort;
  return how(wayText(entry), entry.shoulders ? shoulders(at, have, need) : past(at, have, need, entry.opened));
}

/** What to widen where no zip is enough. */
function widenText(entry: EntryView): string {
  if (entry.widen.length === 0) return strings.entry.noRemedy;
  return strings.entry.widen(entry.widen.map((w) => ({ at: w.at, cm: wholeCm(w.mm) })), entry.widenZips);
}

const lower = (s: string): string => s.charAt(0).toLowerCase() + s.slice(1);
const upper = (s: string): string => s.charAt(0).toUpperCase() + s.slice(1);

/** "You cannot get into it yet: it does not go past the bust", then the measure and what to do. */
function firstOf(entry: EntryView, measured: string | null, remedy: string): { head: string; rest: string } {
  const why = entry.at === null || measured === null ? strings.entry.no.any : stuck(entry, entry.at);
  const head = why === strings.entry.no.any ? strings.entry.notYet : `${strings.entry.notYet}: ${lower(why)}`;
  return { head, rest: [measured === null ? '' : `${upper(measured)}.`, remedy].filter((s) => s !== '').join(' ') };
}

/** What does not get through the tight place. */
function stuck(entry: EntryView, at: EntryPlace): string {
  const no = strings.entry.no;
  if (entry.shoulders) return no.shoulders;
  if (at === 'sleeve' || at === 'armhole') return no.hand;
  if (at === 'leg') return no.foot;
  if (entry.way === 'head') return at === 'neckline' || at === 'top' ? no.head : at === 'bust' || at === 'waist' ? no.bust : no.any;
  if (entry.way === 'feet') return at === 'waist' || at === 'hips' || at === 'hem' ? no.hips : no.any;
  return no.any;
}

function wayText(entry: EntryView): string {
  if (entry.way === 'undone') return strings.entry.undone[entry.side ?? 'line'];
  return entry.way === 'head' ? strings.entry.head : strings.entry.feet;
}

/** The button of the zip the core proposes, or of the two: one tap puts both. */
function zipAction({ remedy, also }: EntryView, closures: PatternView['closures'], letter: (label: number) => string): EntryAction | null {
  const first = remedy?.parts[0];
  if (remedy === null || first === undefined) return null;
  const has = remedy.parts.some((p) => closures?.some((c) => c.curve === p.curve && c.problem === null) === true);
  const zipOf = (r: typeof remedy) => ({ cm: wholeCm(r.mm), seam: letter(r.label) });
  if (also !== null) return { curve: first.curve, text: strings.entry.putTwo, title: strings.entry.putTwoTitle(zipOf(remedy), zipOf(also)) };
  return { curve: first.curve, text: has ? strings.entry.longer : strings.entry.put, title: strings.entry.putTitle(zipOf(remedy)) };
}

/** The sentence and its button; `null` where the core says nothing. */
export function entryLine(pattern: Pick<PatternView, 'entry' | 'closures'> | null | undefined, letter: (label: number) => string): EntryLine | null {
  const entry = pattern?.entry;
  if (entry == null) return null;
  // Not known, but for the zip with which the wearer surely gets in.
  if (entry.verdict === 'unknown') {
    const action = zipAction(entry, pattern?.closures, letter);
    return action === null ? null : { tone: 'info', text: entry.also === null ? strings.entry.unsure : strings.entry.unsureTwo, action };
  }
  if (entry.way === null) return null;
  const measured = entry.at === null ? null : measure(entry, entry.at);
  switch (entry.verdict) {
    case 'yes':
      return { tone: 'ok', text: wayText(entry), action: null };
    case 'just':
      return { tone: 'info', text: entry.at === null ? wayText(entry) : justText(entry, entry.at), action: null };
    case 'stretch':
      return measured === null ? null : { tone: 'info', text: strings.entry.stretch(measured), action: null };
    case 'no': {
      const action = zipAction(entry, pattern?.closures, letter);
      const what = entry.at === null || measured === null ? strings.entry.no.any : `${stuck(entry, entry.at)}: ${measured}`;
      if (action === null) return { tone: 'warn', text: `${what}. ${widenText(entry)}`, action: null, first: firstOf(entry, measured, widenText(entry)) };
      if (entry.also !== null) return { tone: 'warn', text: `${what}. ${strings.entry.two}`, first: firstOf(entry, measured, strings.entry.two), action };
      return { tone: 'warn', text: `${what}.`, first: firstOf(entry, measured, ''), action };
    }
  }
}

/** The sentence under the way in: what the core closed with the last buttons, else the first opening too many. */
export function buttonsLine(spare: readonly SpareOpening[] | undefined, done: ButtonsNote | undefined): { tone: 'info' | 'warn'; text: string } | null {
  if (done !== undefined) {
    const sewn = !done.sewn ? null : done.curve === CENTRE_BACK ? 'front' : 'back';
    return { tone: 'info', text: strings.entry.buttonsDone(sewn, done.zip) };
  }
  const first = spare?.[0];
  if (first === undefined) return null;
  const centre = first.curve === CENTRE_BACK ? 'back' : 'front';
  return { tone: 'warn', text: strings.entry.spare[first.kind]({ centre, zip: first.place }) };
}

/** The edges of the border that is too tight, by piece, to light up on the table; only with a "no". */
export function tightEdges(pattern: Pick<PatternView, 'entry'> | null | undefined): Map<number, number[]> {
  const out = new Map<number, number[]>();
  const entry = pattern?.entry;
  if (entry?.verdict !== 'no') return out;
  for (const e of entry.ring) {
    const list = out.get(e.piece) ?? [];
    // The two halves of the body are one piece on the table.
    if (!list.includes(e.edge)) list.push(e.edge);
    out.set(e.piece, list);
  }
  return out;
}
