import type { Lost, PatternView, TapLosses } from '../generated';
import { strings } from '../strings';
import type { CollarState } from './collarLogic';
import type { ZipState } from './zipLogic';

/**
 * What a tap would take off the pattern, in words, before it is made (`InteractionView.losses`), and what of the
 * garment is off it already. The core decides both: a zip in the seam of a flounce leaves no room for the flounce.
 */

const ORDER: readonly (keyof Lost)[] = ['flounce', 'fly', 'zip', 'slit', 'pocket', 'band', 'facing', 'collar', 'cuff'];

const kinds = (lost: Lost | undefined, but?: keyof Lost): (keyof Lost)[] => (lost === undefined ? [] : ORDER.filter((k) => lost[k] && k !== but));

/** What a tool is, in its first sentence, before what its tap takes away: two lines are read, four are not. A warning stays whole. */
const brief = ({ help, tone }: { help: string; tone: 'info' | 'warn' }): string => (tone === 'warn' ? help : (/^.*?[.!](?= |$)/.exec(help)?.[0] ?? help));

/** A switch with what its tap takes away after its sentence; `but` is what that sentence says already. */
export function withLoss<S extends { on: boolean; disabled?: boolean; help: string; tone: 'info' | 'warn' }>(state: S, lost: Lost | undefined, but?: keyof Lost): S {
  const gone = kinds(lost, but);
  if (gone.length === 0 || state.on || state.disabled === true) return state;
  return { ...state, help: `${brief(state)} ${strings.losses.tap(gone)} ${strings.losses.undo}`, tone: 'warn' };
}

/** After the sentence about the zip the garment needs. */
export function remedyLoss(lost: Lost | undefined): string | null {
  const gone = kinds(lost);
  return gone.length === 0 ? null : strings.losses.zip(gone);
}

const named = (names: readonly string[], text: string): string => `${strings.losses.of(names.map((n, i) => (i === 0 ? n : n.toLowerCase())))}: ${text.charAt(0).toLowerCase()}${text.slice(1)}`;

/** One sentence under several taps: it names the tap it is about, or all those that take the same away. */
function each(taps: readonly { name: string; gone: (keyof Lost)[] }[]): string | null {
  const same = new Map<string, { names: string[]; gone: (keyof Lost)[] }>();
  for (const { name, gone } of taps) {
    if (gone.length === 0) continue;
    const own = same.get(gone.join());
    if (own === undefined) same.set(gone.join(), { names: [name], gone });
    else own.names.push(name);
  }
  return same.size === 0 ? null : [...same.values()].map((s) => named(s.names, strings.losses.tap(s.gone))).concat(strings.losses.undo).join(' ');
}

/** What the chips of the centre selected take away: laid on the fold, sewn, left open, buttoned. */
export function centreLoss(lost: Pick<TapLosses, 'fold' | 'seam' | 'open' | 'buttons'> | undefined): string | null {
  const { centreKind, buttons } = strings.table;
  return each([
    { name: centreKind.fold, gone: kinds(lost?.fold) },
    { name: centreKind.seam, gone: kinds(lost?.seam) },
    { name: centreKind.open, gone: kinds(lost?.open) },
    { name: buttons, gone: kinds(lost?.buttons) },
  ]);
}

/**
 * The choice of a neckline, with what its other finishes take away after its sentence. What the finish chosen now
 * gives up is told but is no warning: that is the choice itself.
 */
export function neckLoss(state: CollarState, lost: Pick<TapLosses, 'collar' | 'facing' | 'frontZip'> | undefined): CollarState {
  return finishLoss(zipRefusal(state, kinds(lost?.frontZip)), lost);
}

/** The refusal that offers a zip down the front, with what that zip takes away. */
function zipRefusal(state: CollarState, gone: (keyof Lost)[]): CollarState {
  if (!state.zip || state.refused === null || gone.length === 0) return state;
  const refused = `${state.refused} ${strings.losses.zip(gone)}`;
  return state.help === state.refused ? { ...state, refused, help: refused, tone: 'warn' } : { ...state, refused };
}

function finishLoss(state: CollarState, lost: Pick<TapLosses, 'collar' | 'facing'> | undefined): CollarState {
  const taps = [
    { finish: 'facing', name: strings.facing.name, gone: state.options.includes('facing') ? kinds(lost?.facing) : [] },
    { finish: 'collar', name: strings.collar.name, gone: state.can ? kinds(lost?.collar) : [] },
  ].filter((tap) => tap.finish !== state.chosen);
  const text = each(taps);
  if (text === null) return state;
  const more = taps.some((tap) => tap.gone.some((k) => k !== state.chosen));
  return { ...state, help: `${more && !state.ahead ? brief(state) : state.help} ${text}`, tone: more ? 'warn' : state.tone, ahead: state.ahead || more };
}

/** The zip and the slit share one sentence. */
export function seamLoss(zip: ZipState | null, slit: ZipState | null, lost: Pick<TapLosses, 'zip' | 'slit'> | undefined): string | null {
  const of = (state: ZipState | null, own: Lost | undefined) => (state === null || state.on || state.disabled ? [] : kinds(own));
  return each([
    { name: strings.zip.name, gone: of(zip, lost?.zip) },
    { name: strings.slit.name, gone: of(slit, lost?.slit) },
  ]);
}

type Table = Partial<Pick<PatternView, 'flounces' | 'closures' | 'slits' | 'pockets' | 'bands' | 'facings' | 'collars' | 'cuffs' | 'laps'>>;

/** The first thing of the garment that is not on the pattern, and why: whatever is selected, nothing goes unsaid. */
export function offPattern(pattern: Table | null): string | null {
  const { off } = strings.losses;
  const first = <P extends string>(list: readonly { problem: P | null }[] | undefined, what: string, why: Record<P, string>): string | null => {
    const problem = list?.find((x) => x.problem !== null)?.problem ?? null;
    return problem === null ? null : `${what} ${why[problem]}`;
  };
  return (
    first(pattern?.flounces, off.flounce, strings.flounce.problem) ??
    first(pattern?.closures, off.zip, strings.zip.problem) ??
    first(pattern?.slits, off.slit, strings.slit.problem) ??
    first(pattern?.pockets, off.pocket, strings.pocket.problem) ??
    first(pattern?.bands, off.band, strings.band.problem) ??
    first(pattern?.facings, off.facing, strings.facing.problem) ??
    first(pattern?.collars, off.collar, strings.collar.problem) ??
    first(pattern?.cuffs, off.cuff, strings.cuff.problem) ??
    // Under the crotch the centre always stays sewn: the buttons above it hold.
    first(pattern?.laps?.filter((lap) => lap.problem !== 'crotch'), off.buttons, strings.table.buttonsProblem)
  );
}
