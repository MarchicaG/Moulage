import type { Lost, PatternView, TapLosses } from '../generated';
import { strings } from '../strings';
import type { CollarState } from './collarLogic';
import { because } from './elasticLogic';
import type { ZipState } from './zipLogic';

/**
 * What a tap would take off the pattern, in words, before it is made (`InteractionView.losses`), and what of the
 * garment is off it already. The core decides both: a zip in the seam of a flounce leaves no room for the flounce.
 */

const ORDER: readonly (keyof Lost)[] = ['flounce', 'fly', 'zip', 'slit', 'pocket', 'band', 'facing', 'collar', 'cuff', 'elastic', 'buttons', 'open'];

const kinds = (lost: Lost | undefined): (keyof Lost)[] => (lost === undefined ? [] : ORDER.filter((k) => lost[k]));

/** What a tool is, in its first sentence, before what its tap takes away: two lines are read, four are not. A warning stays whole. */
const brief = ({ help, tone }: { help: string; tone: 'info' | 'warn' }): string => (tone === 'warn' ? help : (/^.*?[.!](?= |$)/.exec(help)?.[0] ?? help));

/**
 * A switch with what its tap takes away after its sentence. `said` is what that sentence says already: with
 * nothing else to go it is left as it is, otherwise all that goes is named together.
 */
export function withLoss<S extends { on: boolean; disabled?: boolean; help: string; tone: 'info' | 'warn' }>(state: S, lost: Lost | undefined, ...said: readonly (keyof Lost)[]): S {
  const gone = kinds(lost);
  if (gone.every((k) => said.includes(k)) || state.on || state.disabled === true) return state;
  return { ...state, help: `${brief(state)} ${strings.losses.tap(gone)} ${strings.losses.undo}`, tone: 'warn' };
}

/** A switch that is on, with what goes with it when it is turned off. */
export function withOffLoss<S extends { on: boolean; help: string; tone: 'info' | 'warn' }>(state: S, lost: Lost | undefined): S {
  const gone = kinds(lost);
  if (gone.length === 0 || !state.on) return state;
  return { ...state, help: `${brief(state)} ${strings.losses.without(gone)}`, tone: 'warn' };
}

/** What the elastic offered beside that zip takes away, once its border is the one selected. */
export function elasticRemedyLoss(lost: Lost | undefined): string | null {
  const gone = kinds(lost);
  return gone.length === 0 ? null : `${named([strings.elastic.name], strings.losses.tap(gone))} ${strings.losses.undo}`;
}

/** After the sentence about the zip the garment needs. */
export function remedyLoss(lost: Lost | undefined): string | null {
  const gone = kinds(lost);
  return gone.length === 0 ? null : strings.losses.zip(gone);
}

const named = (names: readonly string[], text: string): string => `${strings.losses.of(names.map((n, i) => (i === 0 ? n : n.toLowerCase())))}: ${text.charAt(0).toLowerCase()}${text.slice(1)}`;

/** One sentence under several taps: it names the tap it is about, or all those that take the same away. */
function each(taps: readonly { name: string; gone: (keyof Lost)[] }[], say = strings.losses.tap): string | null {
  const same = new Map<string, { names: string[]; gone: (keyof Lost)[] }>();
  for (const { name, gone } of taps) {
    if (gone.length === 0) continue;
    const own = same.get(gone.join());
    if (own === undefined) same.set(gone.join(), { names: [name], gone });
    else own.names.push(name);
  }
  return same.size === 0 ? null : [...same.values()].map((s) => named(s.names, say(s.gone))).concat(strings.losses.undo).join(' ');
}

/** What the chips of the centre selected take away: laid on the fold, sewn, left open, buttoned. */
export function centreLoss(lost: Pick<TapLosses, 'fold' | 'seam' | 'open' | 'buttons'> | undefined): string | null {
  const { centreKind, buttons } = strings.table;
  const taps = [
    { name: centreKind.fold, gone: kinds(lost?.fold) },
    { name: centreKind.seam, gone: kinds(lost?.seam) },
    { name: centreKind.open, gone: kinds(lost?.open) },
    { name: buttons, gone: kinds(lost?.buttons) },
  ];
  return each(taps, strings.losses.centre);
}

/**
 * The choice of a neckline, with what its other finishes take away after its sentence. What the finish chosen now
 * gives up is told but is no warning: that is the choice itself.
 */
export function neckLoss(state: CollarState, lost: Pick<TapLosses, 'collar' | 'facing' | 'bias' | 'frontZip'> | undefined): CollarState {
  return finishLoss(zipRefusal(state, kinds(lost?.frontZip)), lost);
}

/** The refusal that offers a zip down the front, with what that zip takes away. */
function zipRefusal(state: CollarState, gone: (keyof Lost)[]): CollarState {
  if (!state.zip || state.refused === null || gone.length === 0) return state;
  const refused = `${state.refused} ${strings.losses.zip(gone)}`;
  return state.help === state.refused ? { ...state, refused, help: refused, tone: 'warn' } : { ...state, refused };
}

function finishLoss(state: CollarState, lost: Pick<TapLosses, 'collar' | 'facing' | 'bias'> | undefined): CollarState {
  const taps = [
    { finish: 'bias', name: strings.collar.bias, gone: kinds(lost?.bias) },
    { finish: 'facing', name: strings.facing.name, gone: state.options.includes('facing') ? kinds(lost?.facing) : [] },
    { finish: 'collar', name: strings.collar.name, gone: state.can ? kinds(lost?.collar) : [] },
  ].filter((tap) => tap.finish !== state.chosen);
  const text = each(taps);
  if (text === null) return state;
  const more = taps.some((tap) => tap.gone.some((k) => k !== state.chosen));
  return { ...state, help: `${more && !state.ahead ? brief(state) : state.help} ${text}`, tone: more ? 'warn' : state.tone, ahead: state.ahead || more };
}

/** The zip and the slit share one sentence; a zip that is there says what goes with it. */
export function seamLoss(zip: ZipState | null, slit: ZipState | null, lost: Pick<TapLosses, 'zip' | 'slit'> | undefined): string | null {
  const of = (state: ZipState | null, own: Lost | undefined) => (state === null || state.on || state.disabled ? [] : kinds(own));
  const taps = each([
    { name: strings.zip.name, gone: of(zip, lost?.zip) },
    { name: strings.slit.name, gone: of(slit, lost?.slit) },
  ]);
  const off = zip?.on === true ? kinds(lost?.zip) : [];
  return off.length === 0 ? taps : [strings.losses.noZip(off), taps].filter((s) => s !== null).join(' ');
}

type Table = Partial<Pick<PatternView, 'flounces' | 'closures' | 'slits' | 'pockets' | 'bands' | 'facings' | 'collars' | 'cuffs' | 'laps' | 'pieces' | 'elastics' | 'elasticEdges'>>;

/** The first thing of the garment that is not on the pattern, and why: whatever is selected, nothing goes unsaid. */
export function offPattern(pattern: Table | null): string | null {
  const { off } = strings.losses;
  const table = { pieces: pattern?.pieces ?? [], elastics: pattern?.elastics, elasticEdges: pattern?.elasticEdges };
  // `held`: what the core says where the border has an elastic, which is no waistband for who reads it.
  const first = <P extends string>(list: readonly { problem: P | null; curve?: number }[] | undefined, what: string, why: Record<P, string>, held?: P): string | null => {
    const it = list?.find((x) => x.problem !== null);
    if (it === undefined || it.problem === null) return null;
    const words = why[it.problem];
    return `${what} ${it.problem === held && it.curve !== undefined ? because(table, it.curve, words) : words}`;
  };
  return (
    first(pattern?.flounces, off.flounce, strings.flounce.problem, 'band') ??
    first(pattern?.closures, off.zip, strings.zip.problem) ??
    first(pattern?.slits, off.slit, strings.slit.problem) ??
    first(pattern?.pockets, off.pocket, strings.pocket.problem) ??
    first(pattern?.bands, off.band, strings.band.problem, 'taken') ??
    first(pattern?.facings, off.facing, strings.facing.problem, 'band') ??
    first(pattern?.collars, off.collar, strings.collar.problem) ??
    first(pattern?.cuffs, off.cuff, strings.cuff.problem) ??
    first(pattern?.elastics, off.elastic, strings.elastic.problem) ??
    // Under the crotch the centre always stays sewn: the buttons above it hold.
    first(pattern?.laps?.filter((lap) => lap.problem !== 'crotch'), off.buttons, strings.table.buttonsProblem)
  );
}
