import { useClient, useCoreSlice } from '../core/react';
import { strings } from '../strings';
import { MeasureRow } from './MeasureRow';
import { SizeChips } from './SizeChips';
import { isDevMode } from './DevOverlay';
import { FormSwitch } from './FormSwitch';
import { EaseControl } from './EaseControl';
import { FlounceSliders } from './FlounceRow';

/** The Corpo mode: sizes, ease, the flounce of the garment worn, the eight measurements and the tailor's form. */
export function BodyPanel() {
  const avatar = useCoreSlice('avatar');
  const system = useCoreSlice('system');
  const client = useClient();

  return (
    <aside className="panel" data-testid="panel">
      <h1 className="sr-only">{strings.bodyTitle}</h1>
      <section>
        <h2>{strings.sizes}</h2>
        <SizeChips />
      </section>
      <EaseControl />
      <FlounceSliders />
      <section>
      <h2>{strings.measurements}</h2>
      {avatar === null || avatar.measurements.length === 0 ? (
        <p>{strings.loading}</p>
      ) : (
        avatar.measurements.map((m) => <MeasureRow key={m.key} view={m} />)
      )}
      </section>
      <section>
        <FormSwitch />
      </section>
      {/* For who develops: the graphics card and the revision say nothing to who sews. */}
      <p className="status" data-testid="status-line" hidden={!isDevMode()}>
        {system === null
          ? strings.loading
          : `${system.adapterName} · ${system.backend} · ${
              window.isSecureContext ? strings.secureContext : strings.insecureContext
            } · ${strings.revision} ${client.getRevision()}`}
      </p>
    </aside>
  );
}
