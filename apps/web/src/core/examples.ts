import type { CoreClient } from './client';

/**
 * The reference garments as examples to open (M2, "capi d'esempio"). The documents are the
 * JSON files of `tests/golden/`, the same bytes the core's tests check; each is its own
 * chunk, fetched only when opened. The core validates them (`openExample`), the UI only
 * passes the text along. An example brings its lines, pieces and settings and goes on the
 * body as it is: the measurements and the form the user set stay (M2 review M1).
 *
 * The examples are the garments traced for the mirror (M3-T20, `gonna-piega`, `corpetto-piega`):
 * the half garments of `tests/golden/gonna` and `corpetto` (mirror off) stay as golden files
 * and are not offered. `gonna-ruota` is the skirt at half a circle (M3-T27), traced for the mirror like the others. An example brings its own state of the mirror (the whole document is
 * replaced in the one undo step, which gives the mirror of before back too).
 *
 * `corpetto-manica` is the bodice with an ease of 10 mm and a short sleeve as traced, and `manica-sbuffo` the same
 * with the crown opened ×1.4 and the hem gathered ×1.6 (M3-T35): the golden `tests/golden/corpetto-manica`, beside
 * which the traced one is written by the same recipe. An example brings its ease too.
 *
 * `abito` is the dress (M3-T41, `tests/golden/abito`): the bodice with its four darts and the skirt at half a circle
 * sharing one waist, an ease of 5 mm.
 *
 * `pantaloni` and `manica-lunga` (M7, `tests/golden/pantaloni`, `corpetto-manica-lunga`): trousers down to the ankle
 * with a back dart, and the bodice with a sleeve in two pieces down to the wrist, both with an ease of 10 mm; the
 * leg falls straight from the hips and the foot goes through, the hem of the sleeve is opened ×1.3 for the hand. `tuta` and `abito-lungo` (`tests/golden/`): the bodice
 * without sleeves sewn to those trousers, and the bodice with that sleeve on a flared skirt down to the ankle.
 *
 * `pantaloni`, `gonna` and `gonna-ruota` open closed at the waist (M8-T19): a zip and a waistband. They are the
 * `esempio.json` beside the golden garment, which is that garment and nothing else added
 * (`crates/mou-core/tests/examples_closed.rs`).
 *
 * `pantaloni-patta` (M8, `tests/golden/`) are the same trousers with a fly at the centre front instead of the zip at
 * the side, and the waistband.
 *
 * `abito-tasche` (M8) is `abito` with a facing on the neckline and on the armholes and a pocket in each side seam:
 * the document the app saved after those taps, kept here because it is no golden garment.
 *
 * `camicetta` and `abito-chemisier` (M8, `tests/golden/`) are buttoned in front: the bodice with its puffed sleeve,
 * and the dress buttoned down to the hem. Both open with a shirt collar (M10): the `esempio.json` beside them.
 *
 * `camicia` (M10, `tests/golden/`) is a whole shirt: buttons, collar, and long sleeves gathered into a cuff.
 *
 * `gonna-volant` and `abito-volant` (M8, `tests/golden/`) have a flounce: the guided skirt one in the place of its hem,
 * the dress one in each side seam of its skirt.
 *
 * `abito-monospalla` (M6-T07) is the one-shoulder dress opened from its sketch (`tests/sketches/abito-monospalla.json`):
 * it goes through `drawSketch` like a sentence of the model would, and the garment is kept in one undo step.
 */
export const EXAMPLES = ['gonna', 'gonna-ruota', 'gonna-volant', 'corpetto', 'corpetto-manica', 'manica-sbuffo', 'manica-lunga', 'pantaloni', 'pantaloni-patta', 'tuta', 'abito', 'abito-tasche', 'abito-volant', 'camicia', 'camicetta', 'abito-chemisier', 'abito-lungo', 'abito-monospalla'] as const;
export type ExampleName = (typeof EXAMPLES)[number];

const SOURCES: Record<ExampleName, () => Promise<{ default: string }>> = {
  gonna: () => import('../../../../tests/golden/gonna-piega/esempio.json?raw'),
  'gonna-ruota': () => import('../../../../tests/golden/gonna-ruota/esempio.json?raw'),
  'gonna-volant': () => import('../../../../tests/golden/gonna-volant/project.json?raw'),
  corpetto: () => import('../../../../tests/golden/corpetto-piega/project.json?raw'),
  'corpetto-manica': () => import('../../../../tests/golden/corpetto-manica/tracciata.json?raw'),
  'manica-sbuffo': () => import('../../../../tests/golden/corpetto-manica/project.json?raw'),
  'manica-lunga': () => import('../../../../tests/golden/corpetto-manica-lunga/project.json?raw'),
  pantaloni: () => import('../../../../tests/golden/pantaloni/esempio.json?raw'),
  'pantaloni-patta': () => import('../../../../tests/golden/pantaloni-patta/project.json?raw'),
  tuta: () => import('../../../../tests/golden/tuta/project.json?raw'),
  'abito-lungo': () => import('../../../../tests/golden/abito-lungo/project.json?raw'),
  abito: () => import('../../../../tests/golden/abito/project.json?raw'),
  'abito-tasche': () => import('./abito-tasche.json?raw'),
  'abito-volant': () => import('../../../../tests/golden/abito-volant/project.json?raw'),
  camicia: () => import('../../../../tests/golden/camicia/project.json?raw'),
  camicetta: () => import('../../../../tests/golden/camicetta/esempio.json?raw'),
  'abito-chemisier': () => import('../../../../tests/golden/abito-chemisier/esempio.json?raw'),
  'abito-monospalla': () => import('../../../../tests/sketches/abito-monospalla.json?raw'),
};

/** The examples that are a sketch, not a document. */
const SKETCHES: ReadonlySet<ExampleName> = new Set(['abito-monospalla']);
let sketchGesture = 910_000;

/** Sends a sketch, waits for the core to accept it and bring the garment, and keeps it (ends the gesture). */
function drawSketchExample(client: CoreClient, json: string, waitMs = 30_000): Promise<void> {
  return new Promise((resolve, reject) => {
    const gesture = sketchGesture++;
    const before = client.getState()?.sketch?.attempt ?? 0;
    const done = (error: Error | null) => {
      off();
      clearTimeout(timer);
      if (error === null) resolve();
      else {
        client.dispatch({ type: 'cancelGesture', gesture });
        reject(error);
      }
    };
    const off = client.subscribe(() => {
      const s = client.getState();
      const sketch = s?.sketch;
      if (sketch === undefined || sketch.attempt <= before) return;
      if (sketch.state === 'refused' || sketch.state === 'declined') return done(new Error(`sketch ${sketch.state}`));
      // The garment of this attempt is on the scene (not only accepted and waiting for the pen).
      if (sketch.state === 'accepted' && sketch.shown) {
        client.dispatch({ type: 'endGesture', gesture });
        done(null);
      }
    });
    const timer = setTimeout(() => done(new Error('sketch timed out')), waitMs);
    client.dispatch({ type: 'drawSketch', json, gesture });
  });
}

export function isExample(name: string | null): name is ExampleName {
  return name !== null && (EXAMPLES as readonly string[]).includes(name);
}

/**
 * Opens an example in place of the lines and pieces of the current document, on the current
 * body: one undo step in the core. Resolves once the command is queued; a failed fetch rejects.
 */
export async function openExample(client: CoreClient, name: ExampleName): Promise<void> {
  const json = (await SOURCES[name]()).default;
  if (SKETCHES.has(name)) return drawSketchExample(client, json);
  client.dispatch({ type: 'openExample', json });
}

/** The example named by `?example=` or `?esempio=` in the address, if any. */
export function exampleFromUrl(search: string): ExampleName | null {
  const query = new URLSearchParams(search);
  return ['example', 'esempio'].map((key) => query.get(key)).find(isExample) ?? null;
}
