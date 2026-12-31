import { useClient, useCoreSlice } from '../core/react';
import { EXAMPLES, openExample, type ExampleName } from '../core/examples';
import { strings } from '../strings';
import { documentEmpty, exampleRefusedText } from './examplesLogic';
import { garmentName } from './garmentName';
import { notify } from './Toasts';
import { noticeReplaced, unsavedNow } from './fileSession';
import { wearNow } from './wornLogic';

/** The notice for a failed example: refused or declined sketch, or a timeout; `null` for anything else. */
export function exampleFailureNotice(e: unknown, sketch: Parameters<typeof exampleRefusedText>[0]): string | null {
  if (!(e instanceof Error)) return null;
  if (e.message === 'sketch refused' || e.message === 'sketch declined') return exampleRefusedText(sketch);
  if (e.message === 'sketch timed out') return strings.exampleTimedOut;
  return null;
}

/**
 * Opens an example. Opening is one undo step in the core, so nothing is asked first: when the
 * current document had something, a notice says how to get it back.
 */
export function useOpenExample(): (name: ExampleName) => void {
  const client = useClient();
  const lines = useCoreSlice('lines');
  const pieces = useCoreSlice('pieces');
  const empty = documentEmpty(lines, pieces);
  return (name) => {
    const unsaved = unsavedNow(client);
    openExample(client, name).then(
      () => {
        garmentName.fromExample(name);
        const text = strings.exampleOpened.replace('{name}', strings.example[name]);
        if (!empty) noticeReplaced(client, false, unsaved, text, text);
        wearNow(client);
      },
      (e: unknown) => {
        console.warn('example not loaded', e);
        // A sketch the check refused on this body (far off the table): say so, in words.
        const text = exampleFailureNotice(e, client.getState()?.sketch);
        if (text !== null) notify(text);
      },
    );
  };
}

/** One button per example, for the start hint. */
export function ExampleButtons() {
  const open = useOpenExample();
  return (
    <span className="example-buttons">
      {EXAMPLES.map((name) => (
        <button key={name} data-testid={`example-${name}`} onClick={() => open(name)}>
          {strings.example[name]}
        </button>
      ))}
    </span>
  );
}
