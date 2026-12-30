import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import './styles.css';
import { App } from './App';
import { CoreProvider } from './core/react';
import { exampleFromUrl, openExample } from './core/examples';
import { InitError, WasmClient, publishStatus } from './core/wasmClient';
import { mirrorOffFromUrl } from './ui/fileLogic';
import { startAutosave, startResume } from './ui/fileSession';
import { wearOpenedExample } from './ui/wornLogic';
import { language, onLanguage, setLanguage } from './i18n';
import { strings } from './strings';

const root = createRoot(document.getElementById('root') as HTMLElement);

function showProblem(title: string, reason: string): void {
  root.render(
    <div className="unsupported" data-testid="problem">
      <h1>{title}</h1>
      <p>{reason}</p>
    </div>,
  );
}

function unsupported(reason: string, message: string): void {
  showProblem(strings.noGpuTitle, reason);
  publishStatus('unsupported', { message });
}

async function boot(): Promise<void> {
  // The page and, once it is there, the core: before the first update.
  setLanguage(language);
  publishStatus('loading');
  // `?tavolo=finto`: the sample table on the fake client, without WebGPU (to look at the table).
  if (new URLSearchParams(window.location.search).get('tavolo') === 'finto') {
    const { bootSample } = await import('./core/sampleApp');
    bootSample(root);
    return;
  }
  if (!window.isSecureContext) return unsupported(strings.insecureContextReason, 'insecure context');
  if (!('gpu' in navigator)) return unsupported(strings.noWebGpuReason, 'navigator.gpu missing');

  // Canvas and client live outside React so StrictMode cannot initialise them twice (D13).
  const canvas = document.createElement('canvas');
  let client: WasmClient;
  try {
    client = await WasmClient.create(canvas);
  } catch (e) {
    const err = e instanceof InitError ? e : new InitError(null, String(e));
    console.error(err.message);
    const kind = err.failure?.kind;
    if (kind === 'noWebGpu' || kind === 'noAdapter') {
      return unsupported(strings.initFailure[kind], err.message);
    }
    showProblem(strings.errorTitle, kind === undefined ? strings.errorReason : strings.initFailure[kind]);
    publishStatus('error', { message: err.message });
    return;
  }
  client.dispatch({ type: 'setLanguage', lang: language });
  // `?example=gonna|corpetto` (or `?esempio=`) opens a reference garment at startup (trials and e2e tests).
  const example = exampleFromUrl(window.location.search);
  if (example !== null) {
    openExample(client, example).then(
      () => wearOpenedExample(client),
      (e: unknown) => console.warn('example not loaded', e),
    );
  }
  // The work of last time comes back unless an example was asked for; from now on it is kept.
  if (example === null) startResume(client, window.location.search);
  // `?specchio=0`: a project that starts with the Specchio off (one undo step, like the switch).
  if (example === null && mirrorOffFromUrl(window.location.search)) {
    client.dispatch({ type: 'edit', edit: { type: 'setSymmetry', on: false }, gesture: client.beginGesture() });
  }
  startAutosave(client);
  // The names and the print of the core; the interface follows by itself (`App`).
  onLanguage((lang) => client.dispatch({ type: 'setLanguage', lang }));
  root.render(
    <StrictMode>
      <CoreProvider client={client}>
        <App canvas={canvas} />
      </CoreProvider>
    </StrictMode>,
  );
}

void boot();
