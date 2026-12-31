import type { Command, ElasticAt, ElasticChip, ElasticView, EntryView, GestureId, PatternView, SelectionView } from '../generated';
import { ELASTIC_WAIST_MM } from '../generated';
import { strings } from '../strings';

/**
 * The elastic of a waist or of the end of a sleeve or of a leg as the UI says it (M11,
 * `docs/plans/M11-elastico.md`). The core decides where it goes, how much the border opens for it, what the tap
 * takes away and when it is taken back (`InteractionView.elastic`, `PatternView.elastics`): here are only its
 * words and the commands of a tap.
 */

/** What the switch shows; `null` when the line selected is not one for it. */
export interface ElasticState {
  /** The line of the elastic: another one of the same border may be the one selected. */
  curve: number;
  at: ElasticAt;
  on: boolean;
  /** The tap was just taken back: `help` says why. */
  disabled: boolean;
  /** Of the elastic that is there, or the one a tap puts, mm. */
  heightMm: number;
  /** It holds: its width can be dragged, within `range`. */
  holds: boolean;
  range: { min: number; max: number };
  help: string;
  tone: 'info' | 'warn';
}

type Table = Pick<PatternView, 'pieces'> & Partial<Pick<PatternView, 'elastics' | 'elasticEdges'>>;

const lineOf = (selection: SelectionView | null): number | null => (selection?.type === 'edge' ? selection.curve : selection?.type === 'curve' ? selection.id : null);

/** The elastic of the border `curve` is part of, whether it holds or not. */
function elasticAt(pattern: Table | null, curve: number): ElasticView | undefined {
  const list = pattern?.elastics ?? [];
  const along = (pattern?.elasticEdges ?? []).find((e) => pattern?.pieces.find((p) => p.id === e.piece)?.edges[e.edge]?.curve === curve);
  return list.find((v) => v.curve === curve) ?? (along === undefined ? undefined : list[along.band]);
}

/** The line of the elastic that holds the border `curve` is part of; `null` without one. */
export function elasticOn(pattern: Table | null, curve: number | null): number | null {
  const own = curve === null ? undefined : elasticAt(pattern, curve);
  return own === undefined || own.problem !== null ? null : own.curve;
}

/** Why something else is not on a border: for the core an elastic is a band, for who reads it is an elastic. */
export function because(pattern: Table | null, curve: number, words: string): string {
  return elasticOn(pattern, curve) === null ? words : strings.elastic.here;
}

/**
 * Whether the free edge selected is of half a garment drawn with Mirror off: the core cannot tell its borders
 * (`entry.silence`), so it names no waist, and a waistband or an elastic is not offered.
 */
export function asksMirror(pattern: (Pick<PatternView, 'pieces'> & { entry?: Pick<EntryView, 'silence'> }) | null, mirror: boolean, selection: SelectionView | null): boolean {
  if (mirror || selection?.type !== 'edge' || pattern?.entry?.silence !== 'shape') return false;
  const edges = pattern.pieces.find((p) => p.id === selection.piece)?.edges ?? [];
  return edges.some((e) => e.curve === selection.curve && e.kind === 'free' && !e.hem);
}

/** "25 mm": as it is sold. */
export const elasticWidth = (mm: number): string => strings.elastic.width(String(Math.round(mm)));

/** What opens, and what comes back; whole centimetres. */
function onHelp(own: ElasticView): string {
  const [ring, worn] = [own.ringMm, own.wornMm].map((mm) => String(Math.round(mm / 10))) as [string, string];
  const text = ring === worn ? strings.elastic.wide(own.at, ring, own.pair) : strings.elastic.on(own.at, ring, worn, own.pair);
  return own.darts ? `${text} ${strings.elastic.darts}` : text;
}

/** `chip`: what the core says of the line selected; without it there is nothing to offer. */
export function elasticState(pattern: Table | null, selection: SelectionView | null, chip: ElasticChip | undefined): ElasticState | null {
  const curve = lineOf(selection);
  if (pattern === null || curve === null || chip === undefined) return null;
  const own = elasticAt(pattern, chip.curve);
  const range = { min: chip.minMm, max: chip.mostMm };
  if (own !== undefined) {
    const state = { curve: own.curve, at: own.at, on: true, disabled: false, heightMm: own.widthMm, range };
    if (own.problem !== null) return { ...state, holds: false, help: strings.elastic.problem[own.problem], tone: 'warn' };
    return { ...state, holds: true, help: onHelp(own), tone: 'info' };
  }
  const state = { curve: chip.curve, at: chip.at, on: false, heightMm: firstWidth(chip), holds: false, range };
  if (chip.problem !== null) return { ...state, disabled: true, help: strings.elastic.problem[chip.problem], tone: 'warn' };
  return { ...state, disabled: false, help: strings.elastic.offer[chip.at], tone: 'info' };
}

/** The usual one of a waist; the narrowest in a hem. */
const firstWidth = ({ at, minMm }: Pick<ElasticChip, 'at' | 'minMm'>): number => (at === 'waist' ? ELASTIC_WAIST_MM : minMm);

/** The elastic `curve` taken off in the step of what takes its place. */
export const elasticOff = (curve: number, gesture: GestureId): Command => ({ type: 'setElastic', curve, mm: null, gesture });

/** The elastic offered beside "open this seam", where the border too tight is one that takes it. */
export interface ElasticRemedy {
  piece: number;
  curve: number;
  mm: number;
  /** Something of the garment may go with the tap: the border is selected first, and then it is said. */
  ask: boolean;
}

type Shut = Table & Partial<Pick<PatternView, 'waist' | 'bands' | 'facings' | 'closures' | 'slits' | 'flounces' | 'laps'>> & { entry?: Pick<EntryView, 'verdict' | 'at' | 'ring'> };

/** Nobody gets in, and it is the waist that stops the body: one tap there is an elastic. */
export function elasticRemedy(pattern: Shut | null | undefined, selection: SelectionView | null): ElasticRemedy | null {
  const entry = pattern?.entry;
  if (pattern == null || entry?.verdict !== 'no' || entry.at !== 'waist') return null;
  const edges = entry.ring.flatMap(({ piece, edge }) => {
    const curve = pattern.pieces.find((p) => p.id === piece)?.edges[edge]?.curve;
    return curve === undefined ? [] : [{ piece, curve }];
  });
  // The waist of a dress is no border: there is nothing to hold with an elastic.
  const on = edges.find((e) => pattern.waist?.includes(e.curve));
  if (on === undefined || edges.some((e) => elasticAt(pattern, e.curve) !== undefined)) return null;
  const selected = lineOf(selection);
  const told = edges.some((e) => e.curve === selected);
  const more = [pattern.bands, pattern.facings, pattern.closures, pattern.slits, pattern.flounces, pattern.laps].some((list) => (list?.length ?? 0) > 0);
  return { ...on, mm: ELASTIC_WAIST_MM, ask: more && !told };
}

