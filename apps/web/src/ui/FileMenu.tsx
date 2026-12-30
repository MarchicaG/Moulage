import { useEffect, useRef, useSyncExternalStore, type RefObject } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import { documentEmpty } from './examplesLogic';
import { canStartNew, baseName, currentFile, detectShell, isUnsaved, savedMark } from './fileLogic';
import { openDropped, openFile, openWithShell, resumeStore, saveFile, startNew } from './fileSession';
import { NAME_MAX, garmentName, useGarmentName } from './garmentName';
import { notify } from './Toasts';
import { strings } from '../strings';

/** What the file commands need: the buttons call these, the hidden input and the drop do the rest. */
export interface FileActions {
  save: () => void;
  /** Opens the file picker of the system. */
  pick: () => void;
  startNew: () => void;
  canStartNew: boolean;
  disabled: boolean;
  inputRef: RefObject<HTMLInputElement | null>;
}

/**
 * The file commands: "Salva" downloads the project, "Apri" picks a file (a `.json` dropped on the
 * window does the same), "Nuovo" starts again from empty. Opening and starting new are undo steps
 * of the core, so no question is asked: a notice says that "Annulla" brings the work back.
 */
export function useFileActions(locked: boolean): FileActions {
  const client = useClient();
  const lines = useCoreSlice('lines');
  const pieces = useCoreSlice('pieces');
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    // The desktop shell tells where it saved the file.
    const onSaved = (e: Event) => {
      const path = (e as CustomEvent<unknown>).detail;
      if (typeof path === 'string' && path.endsWith('.mou.json')) notify(strings.file.saved(path));
    };
    const over = (e: DragEvent) => {
      if (e.dataTransfer?.types.includes('Files') === true) e.preventDefault();
    };
    const drop = (e: DragEvent) => {
      const file = e.dataTransfer?.files[0];
      if (file === undefined) return;
      e.preventDefault();
      if (!locked) void openFile(client, file);
    };
    // In the desktop shell the HTML5 drop does not fire: the shell reads the file and says so.
    const onOpen = (e: Event) => {
      if (!locked) void openDropped(client, (e as CustomEvent<unknown>).detail);
    };
    window.addEventListener('mou:saved', onSaved);
    window.addEventListener('mou:open', onOpen);
    window.addEventListener('dragover', over);
    window.addEventListener('drop', drop);
    return () => {
      window.removeEventListener('mou:saved', onSaved);
      window.removeEventListener('mou:open', onOpen);
      window.removeEventListener('dragover', over);
      window.removeEventListener('drop', drop);
    };
  }, [client, locked]);

  return {
    save: () => void saveFile(client, garmentName.get().trim() || null),
    pick: () => {
      const shell = detectShell();
      if (shell === null) inputRef.current?.click();
      else void openWithShell(client, shell);
    },
    startNew: () => void startNew(client),
    canStartNew: canStartNew(lines, pieces),
    disabled: locked,
    inputRef,
  };
}

/** The hidden input of "Apri": always in the page, so a button in a menu that closes still reaches it. */
export function FileInput({ actions }: { actions: FileActions }) {
  const client = useClient();
  return (
    <input
      ref={actions.inputRef}
      data-testid="file-input"
      type="file"
      accept=".json,application/json"
      hidden
      onChange={(e) => {
        const file = e.currentTarget.files?.[0];
        e.currentTarget.value = ''; // the same file can be opened again
        if (file !== undefined) void openFile(client, file);
      }}
    />
  );
}

/** The name of the garment and the three buttons, for the top bar of a desktop screen and the sheet of a phone. */
export function FileButtons({ actions, onPick }: { actions: FileActions; onPick?: () => void }) {
  const run = (f: () => void) => () => {
    f();
    onPick?.();
  };
  const name = useGarmentName();
  const binding = useSyncExternalStore(currentFile.subscribe, currentFile.get);
  const loaded = useCoreSlice('history')?.loaded ?? 0;
  const file = binding !== null && binding.loaded === loaded ? binding.path : null;
  const saved = useSyncExternalStore(savedMark.subscribe, savedMark.get);
  const history = useCoreSlice('history');
  const lines = useCoreSlice('lines');
  const pieces = useCoreSlice('pieces');
  const unsaved = history !== null && isUnsaved(saved, history.step, documentEmpty(lines, pieces));
  return (
    <>
      <input
        className="file-name"
        data-testid="file-name"
        aria-label={strings.file.name}
        value={name}
        maxLength={NAME_MAX}
        placeholder={strings.file.namePlaceholder}
        onChange={(e) => garmentName.set(e.target.value)}
      />
      {file !== null && (
        <span className="file-current" data-testid="file-current" title={file}>
          {baseName(file)}
        </span>
      )}
      {unsaved && (
        <span className="file-unsaved" data-testid="file-unsaved" role="img" aria-label={strings.file.unsavedMark} title={strings.file.unsaved}>
          ●
        </span>
      )}
      <button
        className="quiet"
        data-testid="file-new"
        title={strings.file.newTitle}
        disabled={actions.disabled || !actions.canStartNew}
        onClick={run(actions.startNew)}
      >
        {strings.file.new}
      </button>
      <button className="quiet" data-testid="file-open" title={strings.file.openTitle} disabled={actions.disabled} onClick={run(actions.pick)}>
        {strings.file.open}
      </button>
      <button className="quiet" data-testid="file-save" title={strings.file.saveTitle} onClick={run(actions.save)}>
        {strings.file.save}
      </button>
    </>
  );
}

/**
 * The quiet line after the work of last time came back. It stays until the document changes
 * (an edit, "Nuovo", "Annulla") or is empty.
 */
export function ResumeBar() {
  const client = useClient();
  const history = useCoreSlice('history');
  const lines = useCoreSlice('lines');
  const pieces = useCoreSlice('pieces');
  const resume = useSyncExternalStore(resumeStore.subscribe, resumeStore.get);
  if (resume.history === null || history !== resume.history || documentEmpty(lines, pieces)) return null;
  return (
    <p className="resume-bar" data-testid="resume-bar">
      <span>{strings.file.resumed}</span>
      <button data-testid="resume-new" title={strings.file.resumeNewTitle} onClick={() => void startNew(client)}>
        {strings.file.resumeNew}
      </button>
    </p>
  );
}
