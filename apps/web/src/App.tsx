import { useSyncExternalStore } from 'react';
import { useClient, useCoreSlice } from './core/react';
import { language, onLanguage } from './i18n';
import { strings } from './strings';
import { Shell } from './ui/Shell';

/** Shown in the panel's place when the GPU is lost or the frame loop threw. Recovery is a reload. */
function GpuErrorPanel({ text }: { text: string }) {
  return (
    <aside className="panel gpu-error" role="alert" data-testid="gpu-error">
      <h1>{strings.gpuErrorTitle}</h1>
      <p>{text}</p>
      <button data-testid="reload" onClick={() => window.location.reload()}>
        {strings.reload}
      </button>
    </aside>
  );
}

const currentLanguage = () => language;

/**
 * The whole interface. A change of language draws it again in place, it does not mount it again: a field
 * half typed, the zoom of the table, the open print bar, the canvas and a falling garment stay as they are.
 * For this a `useMemo` or a `memo` that holds text must depend on `language`.
 */
export function App({ canvas }: { canvas: HTMLCanvasElement }) {
  const client = useClient();
  useSyncExternalStore(onLanguage, currentLanguage, currentLanguage);
  const failure = useSyncExternalStore(client.subscribe, client.getFailure, client.getFailure);
  const gpu = useCoreSlice('system')?.gpuStatus ?? 'ok';
  const errorText = failure !== null ? strings.gpuErrorFrame : gpu !== 'ok' ? strings.gpuError[gpu] : null;
  return <Shell canvas={canvas} error={errorText === null ? null : <GpuErrorPanel text={errorText} />} />;
}
