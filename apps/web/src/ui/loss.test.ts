import { afterEach, describe, expect, it } from 'vitest';
import type { ClosureChip, Lost } from '../generated';
import { setLanguage } from '../i18n';
import type { CollarState } from './collarLogic';
import { centreLoss, neckLoss, offPattern, remedyLoss, seamLoss, withLoss, withOffLoss } from './lossLogic';
import { pocketState } from './pocketLogic';
import { toolsOf } from './toolPlan';
import { strings } from '../strings';
import { slitState } from './slitLogic';
import { zipState } from './zipLogic';

const none: Lost = { zip: false, fly: false, slit: false, pocket: false, band: false, facing: false, flounce: false, collar: false, cuff: false, elastic: false, buttons: false, open: false };
const flounce: Lost = { ...none, flounce: true };
const chip = (over: Partial<ClosureChip> = {}): ClosureChip => ({ curve: 4, on: false, labelCm: 20, whole: false, askedCm: null, place: 'line', problem: null, note: null, held: null, ...over });
const switches = (zip: Partial<ClosureChip>, slit: Partial<ClosureChip>) => [zipState(chip(zip))!, slitState(chip(slit))] as const;

describe('quello che un tocco toglie', () => {
  afterEach(() => setLanguage('it'));

  it('si dice prima del tocco, dopo la frase dell’interruttore', () => {
    const off = { on: false, help: 'Offerta.', tone: 'info' as const };
    expect(withLoss(off, flounce)).toEqual({ on: false, help: 'Offerta. Toglie il volant dal cartamodello. «Annulla» rimette tutto.', tone: 'warn' });
    expect(withLoss(off, undefined)).toBe(off);
    expect(withLoss(off, none)).toBe(off);
    expect(withLoss(off, { ...none, elastic: true }).help).toContain('Toglie l’elastico dal cartamodello');
    // Un tocco su quello acceso, o su uno spento per forza, non toglie altro.
    for (const state of [{ ...off, on: true }, { ...off, disabled: true }]) expect(withLoss(state, flounce)).toBe(state);
    // Della paramontura al posto del cinturino lo dice già la sua frase.
    expect(withLoss(off, { ...none, band: true }, 'band')).toBe(off);
    expect(withLoss(off, { ...flounce, elastic: true }, 'band', 'elastic').help).toContain('Toglie il volant e l’elastico');
    expect(withLoss(off, { ...flounce, facing: true }).help).toContain('il volant e la paramontura');
    expect(withLoss(off, { ...none, buttons: true }).help).toContain('Toglie i bottoni dal cartamodello');
  });

  it('il polsino che si toglie dice che cosa va via con lui', () => {
    const on = { on: true, help: 'Alto 6 cm.', tone: 'info' as const };
    expect(withOffLoss(on, flounce)).toMatchObject({ help: 'Alto 6 cm. Spegnerlo toglie anche il volant dal cartamodello.', tone: 'warn' });
  });

  it('cerniera e spacco hanno una frase sola: dice di quale dei due parla', () => {
    const [zip, slit] = switches({}, {});
    expect(seamLoss(zip, slit, { zip: flounce, slit: flounce })).toMatch(/^Cerniera o spacco: toglie il volant/);
    expect(seamLoss(zip, slit, { zip: flounce })).toMatch(/^Cerniera: toglie il volant/);
    expect(seamLoss(zip, slit, { zip: { ...none, slit: true }, slit: flounce })).toMatch(/^Cerniera: toglie lo spacco.*Spacco: toglie il volant/);
    expect(seamLoss(zip, slit, undefined)).toBeNull();
    expect(seamLoss(...switches({ on: true }, { problem: 'noRoom' }), { slit: flounce })).toBeNull();
    // Senza la sua cerniera il capo si apre in un'altra cucitura, quella del volant.
    const off = 'Spegnere la cerniera toglie anche il volant dal cartamodello. «Annulla» rimette tutto.';
    expect(seamLoss(...switches({ on: true }, { problem: 'noRoom' }), { zip: flounce })).toBe(off);
    expect(seamLoss(...switches({ on: true }, {}), { zip: flounce, slit: { ...none, pocket: true } })).toBe(`${off} Spacco: toglie la tasca dal cartamodello. «Annulla» rimette tutto.`);
    expect(seamLoss(zip, null, { zip: flounce, slit: flounce })).toMatch(/^Cerniera: /);
  });

  it('il centro nomina le scelte che tolgono qualcosa', () => {
    const zip: Lost = { ...none, zip: true };
    expect(centreLoss({ fold: zip, open: zip, buttons: zip })).toBe('Piega, aperto o bottoni: toglie la cerniera dal cartamodello. «Annulla» rimette tutto.');
    expect(centreLoss({ fold: { ...none, slit: true } })).toMatch(/^Piega: toglie lo spacco/);
    expect(centreLoss({ fold: flounce, seam: zip })).toMatch(/^Piega: toglie il volant.*Cucitura: toglie la cerniera/);
    // I bottoni che se ne vanno sono quelli dell’altro centro, non quelli del tocco.
    expect(centreLoss({ buttons: { ...none, buttons: true } })).toMatch(/^Bottoni: toglie i bottoni dell’altro centro dal cartamodello/);
    for (const nothing of [undefined, {}, { open: none }]) expect(centreLoss(nothing)).toBeNull();
  });

  it('lo scollo nomina la finitura che toglie qualcosa', () => {
    const neck = (over: Partial<CollarState> = {}) => ({ curve: 0, chosen: 'bias', options: ['bias', 'facing', 'collar'], can: true, refused: null, help: 'Sbieco.', tone: 'info', ahead: false, ...over }) as unknown as CollarState;
    expect(neckLoss(neck(), { collar: flounce })).toMatchObject({ help: 'Sbieco. Colletto: toglie il volant dal cartamodello. «Annulla» rimette tutto.', tone: 'warn', ahead: true });
    expect(neckLoss(neck(), undefined)).toEqual(neck());
    expect(neckLoss(neck({ can: false }), { collar: flounce })).toEqual(neck({ can: false }));
    // Che la paramontura prenda il posto del colletto è la scelta stessa: si dice, senza allarme.
    const collar: Lost = { ...none, collar: true };
    expect(neckLoss(neck({ chosen: 'collar' }), { facing: collar })).toMatchObject({ help: expect.stringMatching(/^Sbieco\. Paramontura: toglie il colletto/), tone: 'info', ahead: false });
    expect(neckLoss(neck({ chosen: 'collar' }), { bias: collar })).toMatchObject({ help: expect.stringMatching(/^Sbieco\. Sbieco: toglie il colletto/), tone: 'info' });
    expect(neckLoss(neck({ chosen: 'collar' }), { bias: collar, facing: collar })).toMatchObject({ help: expect.stringMatching(/^Sbieco\. Sbieco o paramontura: toglie il colletto/), tone: 'info' });
    expect(neckLoss(neck({ chosen: 'collar' }), { facing: { ...collar, zip: true } })).toMatchObject({ tone: 'warn', ahead: true });
  });

  it('la cerniera proposta al posto del colletto dice che cosa toglie', () => {
    const refusal = { can: false, zip: true, refused: 'No.', help: 'No.', ahead: true } as Partial<CollarState>;
    const neck = (over: Partial<CollarState>) => ({ curve: 0, chosen: 'bias', options: ['bias', 'facing', 'collar'], tone: 'info', ...refusal, ...over }) as unknown as CollarState;
    const said = 'No. La cerniera toglie il volant dal cartamodello. «Annulla» rimette tutto.';
    expect(neckLoss(neck({}), { frontZip: flounce })).toMatchObject({ help: said, refused: said, tone: 'warn' });
    // Beside a facing the reason is asked for: the sentence shown is that of the facing.
    expect(neckLoss(neck({ chosen: 'facing', help: 'Paramontura.' }), { frontZip: flounce })).toMatchObject({ help: 'Paramontura.', refused: said });
    expect(neckLoss(neck({ zip: false }), { frontZip: flounce })).toEqual(neck({ zip: false }));
  });

  it('un interruttore che non si può usare dice solo perché, in ogni riga', () => {
    const [zip, slit] = switches({ problem: 'shutOut' }, { problem: 'noRoom' });
    expect(seamLoss(zip, slit, { zip: flounce, slit: flounce })).toBeNull();
    // Beside one that can be used, the loss is of that one alone.
    const [off, on] = switches({ problem: 'shutOut' }, {});
    expect(seamLoss(off, on, { zip: flounce, slit: flounce })).toMatch(/^Spacco: toglie il volant/);
    const pocket = pocketState({ curve: 4, on: false, problem: 'short' }, null)!;
    const cuff = { on: false, disabled: true, help: strings.cuff.noRoom, tone: 'info' as const };
    for (const state of [pocket, cuff]) {
      expect(state.disabled).toBe(true);
      expect(withLoss(state, flounce)).toEqual(state);
    }
    // The plan of the edge gives them no warning of a loss either.
    const now = { mode: 'pattern', selection: { type: 'edge', piece: 0, curve: 4 }, closure: chip({ problem: 'shutOut' }), slit: undefined, losses: { zip: flounce } } as unknown as Parameters<typeof toolsOf>[1];
    expect(toolsOf(null, now, 'table', false)).toEqual([expect.objectContaining({ kind: 'zip', off: true })]);
  });

  it('in inglese', () => {
    setLanguage('en');
    const [zip, slit] = switches({}, {});
    expect(seamLoss(zip, slit, { zip: flounce, slit: flounce })).toBe('Zip or slit: takes the flounce off the pattern. “Undo” puts everything back.');
    expect(remedyLoss({ ...flounce, pocket: true })).toBe('The zip takes the flounce and the pocket off the pattern. “Undo” puts everything back.');
    expect(centreLoss({ buttons: { ...none, fly: true } })).toBe('Buttons: takes the zip with its fly off the pattern. “Undo” puts everything back.');
    expect(centreLoss({ fold: flounce, open: flounce })).toBe('Fold or open: takes the flounce off the pattern. “Undo” puts everything back.');
    expect(centreLoss({ fold: { ...none, buttons: true } })).toBe('Fold: takes the buttons of the other centre off the pattern. “Undo” puts everything back.');
    expect(remedyLoss(undefined)).toBeNull();
    expect(remedyLoss({ ...none, collar: true, cuff: true })).toBe('The zip takes the collar and the cuff off the pattern. “Undo” puts everything back.');
    expect(offPattern({ collars: [{ problem: 'closed' }] as never })).toMatch(/^The collar is not on the pattern now\. ./);
    expect(offPattern({ cuffs: [{ problem: 'slit' }] as never })).toMatch(/^The cuff is not on the pattern now\. ./);
    expect(offPattern({ laps: [{ problem: 'bent' }] as never })).toBe('The buttons are not all on the pattern now. The centre is not straight here: the buttons do not fit.');
    expect(offPattern({ laps: [{ problem: 'crotch' }, { problem: null }] as never })).toBeNull();
    for (const kind of ['closures', 'slits', 'pockets'] as const) {
      expect(offPattern({ [kind]: [{ problem: 'unsewn' }] as never })).toMatch(/Its line no longer joins two pieces: put back the piece or the seam that is missing/);
    }
  });
});

describe('quello che non è più nel cartamodello', () => {
  it('si dice con il motivo, qualunque cosa sia scelta', () => {
    expect(offPattern(null)).toBeNull();
    expect(offPattern({ flounces: [], bands: undefined })).toBeNull();
    const slits = [{ problem: null }, { problem: 'noRoom' }] as never;
    expect(offPattern({ slits })).toMatch(/^Lo spacco ora non è nel cartamodello\. /);
    expect(offPattern({ slits, flounces: [{ problem: 'opening' }] as never })).toMatch(/^Il volant ora non è nel cartamodello\. Il volant non ci sta in una cucitura che si apre/);
  });
});
