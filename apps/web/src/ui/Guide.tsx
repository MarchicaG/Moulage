import { useEffect, useRef } from 'react';
import type { Mode, RefLineKey, SnugNote } from '../generated';
import { useClient, useCoreSlice } from '../core/react';
import { detectShell } from './fileLogic';
import { notify } from './Toasts';
import { strings } from '../strings';
import { currentStep, highlightFor, modeToLight, replacesDocument, sketchReplacesGuide, type CurrentStep } from './guideLogic';
import { Icon } from './Icon';
import { SKIRT_RECIPE } from './guideRecipes';
import { guideStore, useGuideState } from './guideStore';
import { clientGestureLocked } from './gestureLock';
import { useCompact } from './layoutLogic';

/** The step the guide shows now, or `null` when it is closed or the core has not answered yet. */
export function useGuideStep(): CurrentStep | null {
  const state = useGuideState();
  const view = useCoreSlice('guide');
  const mode = useCoreSlice('interaction')?.mode ?? 'body';
  const pattern = useCoreSlice('pattern');
  if (!state.open || view === null) return null;
  return currentStep(SKIRT_RECIPE, { view, pattern, mode, downloaded: state.downloaded });
}

/** The mode button to light, when the step is done in another mode. */
export function useGuideMode(): Mode | null {
  const c = useGuideStep();
  return c === null ? null : modeToLight(c);
}

/** "3 di 11 · Tocca la linea dei fianchi e scegli Ricalca": the whole line, for the strip and for the tests. */
export function stepLine(c: CurrentStep): string {
  if (c.step === null) return '';
  const n = strings.guide.step.replace('{n}', String(c.index + 1)).replace('{total}', String(c.total));
  const text = c.needsMode === null ? strings.recipes.skirt[c.step.text] : strings.guide.tapMode.replace('{mode}', strings.mode[c.needsMode]);
  return `${n} · ${text}`;
}

/**
 * The ending line: the time of the first garment once, a plain one after; with the note `snug`
 * of the core (`GuideView.snug`), its verdict as the table says it.
 */
export function doneLine(minutes: number | null, snug: SnugNote | null = null): string {
  const line =
    minutes === null
      ? strings.guide.done
      : strings.guide.doneIn.replace('{minutes}', String(minutes)).replace('{unit}', strings.recipes.minutes(minutes));
  return snug === null ? line : `${line} ${strings.guide.snug.replace('{n}', String(Math.round(snug.pct)))}`;
}

/**
 * The strip of the guide (D104): one step at a time under the top bar, not a mode and not a
 * dialog. It lights the reference of the step on the body and follows the facts of the core.
 */
export function Guide() {
  const client = useClient();
  const state = useGuideState();
  const step = useGuideStep();
  const view = useCoreSlice('guide');
  const compact = useCompact();
  const lit = useRef<RefLineKey | null>(null);
  const want = step === null ? null : highlightFor(step);

  useEffect(() => {
    if (lit.current === want) return;
    lit.current = want;
    client.dispatch({ type: 'highlightReference', line: want });
  }, [client, want]);
  // Gone: nothing stays lit.
  useEffect(
    () => () => {
      if (lit.current !== null) {
        lit.current = null;
        client.dispatch({ type: 'highlightReference', line: null });
      }
    },
    [client],
  );
  // The PDF of the guide: the time stops at the first one.
  // In a browser the PDF is downloaded as soon as it is ready. In the shell the user may cancel the window
  // "Salva": the step is done only when the shell says it wrote a PDF (`mou:saved`).
  useEffect(() => {
    if (detectShell() === null) return client.onEvent((e) => e.type === 'exportReady' && guideStore().pdfDownloaded());
    const saved = (e: Event) => {
      const path = (e as CustomEvent<unknown>).detail;
      if (typeof path === 'string' && path.toLowerCase().endsWith('.pdf')) guideStore().pdfDownloaded();
    };
    window.addEventListener('mou:saved', saved);
    return () => window.removeEventListener('mou:saved', saved);
  }, [client]);
  // The garment is replaced (an example, a file, "Nuovo") while the guide is open: the step would not match
  // the document, so the guide closes and says so. Seen as the commands the page sends, not as the history.
  useEffect(() => {
    const original = client.dispatch;
    const mine = (cmd: Parameters<typeof original>[0]) => {
      if (replacesDocument(cmd.type) && guideStore().get().open) {
        guideStore().close();
        notify(strings.guide.replaced);
      }
      original.call(client, cmd);
    };
    client.dispatch = mine;
    return () => {
      if (client.dispatch === mine) client.dispatch = original;
    };
  }, [client]);

  // A sketch of the model: the guide closes when it is shown, not when it is asked for.
  const shown = useCoreSlice('sketch')?.shown ?? false;
  const wasShown = useRef(shown);
  useEffect(() => {
    const prev = wasShown.current;
    wasShown.current = shown;
    if (sketchReplacesGuide(prev, shown) && guideStore().get().open) {
      guideStore().close();
      notify(strings.guide.replaced);
    }
  }, [shown]);

  if (step === null) return null;
  // On a phone the nodes of the lines already traced can cover the next reference: the strip traces it too.
  const done = step.needsMode === null ? step.step?.done : undefined;
  const offered = compact && done?.kind === 'traced' ? done.line : null;
  const text = step.finished ? doneLine(state.minutes, view?.snug ?? null) : stepLine(step);
  return (
    <div className="guide-strip" role="region" aria-label={strings.guide.region} data-testid="guide-strip" data-step={step.finished ? 'done' : step.index + 1} data-highlight={want ?? ''}>
      <p data-testid="guide-text" role="status">
        {text}
      </p>
      {offered !== null && (
        <button
          type="button"
          className="guide-trace"
          data-testid="guide-trace"
          onClick={() => {
            if (!clientGestureLocked(client)) client.dispatch({ type: 'traceReference', line: offered });
          }}
        >
          {strings.guide.trace}
        </button>
      )}
      <button type="button" className="guide-close icon" data-testid="guide-close" aria-label={strings.guide.close} title={strings.guide.close} onClick={() => guideStore().close()}>
        <Icon name="close" />
      </button>
    </div>
  );
}
