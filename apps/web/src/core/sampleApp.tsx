import { StrictMode } from 'react';
import type { Root } from 'react-dom/client';
import { App } from '../App';
import { CENTRE_BACK, type CollarProblem, type CuffProblem } from '../generated';
import { strings } from '../strings';
import { FakeClient } from './fakeClient';
import { CoreProvider } from './react';
import { SHIRT, sampleShirt } from './sampleShirt';
import { publishStatus } from './wasmClient';

/**
 * `&camicia=1`: a blouse whose neckline takes a collar and whose sleeve takes a cuff (M10). `&colletto=<motivo>`: the
 * collar cannot go, for that reason of `CollarProblem` (`shutOut` with the zip that helps); `&davanti=aperto`: the front opens already; `&polsino=aperto`:
 * the cuff leaves the seam of the sleeve open, `&polsino=corto`: there is no room for one, `&polsino=<motivo>`: it does not hold.
 */
function showShirt(client: FakeClient, query: URLSearchParams): void {
  client.showMirrored(sampleShirt(), [[`1/${CENTRE_BACK}`, 'seam']]);
  const collar = query.get('colletto');
  const problem = collar !== null && collar in strings.collar.problem ? (collar as CollarProblem) : null;
  client.offerCollar(SHIRT.neckline, { problem, addsButtons: query.get('davanti') !== 'aperto', zipMm: problem === 'shutOut' ? 530 : null });
  const cuff = query.get('polsino');
  if (cuff === 'aperto') client.offerCuff(SHIRT.sleeveEnd, { opensMm: 80, opensSeam: 3 });
  else if (cuff === 'corto') client.offerCuff(SHIRT.sleeveEnd, { mostMm: null });
  else client.offerCuff(SHIRT.sleeveEnd, cuff !== null && cuff in strings.cuff.problem ? { problem: cuff as CuffProblem } : {});
}

/**
 * `?tavolo=finto`: the app on the {@link FakeClient} with the sample skirt on the table (margins,
 * cut line, letter A with notches, grain line, the back as a mirrored pair), in Cartamodello. No
 * WebGPU and no WASM: to look at the table and to take its screenshots while the core fills the
 * seams and the cut line (M2-T25). The e2e hook (`__mouE2E`) is the fake client.
 */
export function bootSample(root: Root): void {
  const client = new FakeClient();
  // `&specchio=1`: the sample with the mirror (a piece on the fold, one sewn, one open); `&piega=twoFolds|bent|across`
  // makes the waistband one that cannot lie on the fold (to look at what the table says then).
  const query = new URLSearchParams(window.location.search);
  if (query.get('specchio') === '1') {
    client.showMirroredSampleTable();
    const why = query.get('piega');
    if (why === 'twoFolds' || why === 'bent' || why === 'across') client.refuseFold(2, why);
  } else if (query.get('camicia') === '1') {
    showShirt(client, query);
  } else client.showSampleTable();
  client.dispatch({ type: 'setMode', mode: 'pattern' });
  (window as unknown as { __mouE2E: unknown }).__mouE2E = {
    state: () => client.getState(),
    dispatch: (cmd: Parameters<FakeClient['dispatch']>[0]) => client.dispatch(cmd),
    patternGeometry: () => client.getPatternGeometry(),
    client,
  };
  // The fake client has no frame loop of its own: the moves of a drag go out with the animation frames.
  const tick = (): void => {
    client.runFrame();
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  const canvas = document.createElement('canvas');
  root.render(
    <StrictMode>
      <CoreProvider client={client}>
        <App canvas={canvas} />
      </CoreProvider>
    </StrictMode>,
  );
  publishStatus('ready');
}
