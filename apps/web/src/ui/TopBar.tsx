import { useEffect, useRef, useState } from 'react';
import type { Mode } from '../generated';
import { useClient, useCoreSlice, useDispatch } from '../core/react';
import { describeEdit, strings } from '../strings';
import { EXAMPLES } from '../core/examples';
import { ExamplesMenu } from './ExamplesMenu';
import { useOpenExample } from './ExampleButtons';
import { useCompact } from './layoutLogic';
import { FileButtons, FileInput, useFileActions, type FileActions } from './FileMenu';
import { guideStore } from './guideStore';
import { useGuideMode } from './Guide';
import { Icon } from './Icon';
import { LanguageSwitch } from './LanguageSwitch';
import { SourceLink } from './SourceLink';
import { ViewButtons } from './ViewDock';
import { clientGestureLocked, useGestureLocked } from './gestureLock';

const MODES: readonly Mode[] = ['body', 'lines', 'pieces', 'pattern'];

/**
 * Top bar: the garment with its file and the examples, the four modes in the middle, undo and redo, the language. The
 * preset views are under the body (`ViewDock`). Targets are 32 px for a mouse, 44 px for touch and small
 * windows. On a phone (under 600 px) it is one row: the four modes, undo and redo, and "Altro" for the
 * file, the examples, the views and the language, which open in a sheet under the bar.
 */
export function TopBar() {
  const interaction = useCoreSlice('interaction');
  const history = useCoreSlice('history');
  const dispatch = useDispatch();
  const client = useClient();
  const locked = useGestureLocked();
  const runHistory = (cmd: 'undo' | 'redo') => {
    if (!clientGestureLocked(client)) dispatch({ type: cmd });
  };
  const compact = useCompact();
  const files = useFileActions(locked);
  const guideMode = useGuideMode();
  const mode = interaction?.mode ?? 'body';
  const undoTitle = history?.undoLabel ? `${strings.undo}: ${describeEdit(history.undoLabel)}` : strings.undo;
  const redoTitle = history?.redoLabel ? `${strings.redo}: ${describeEdit(history.redoLabel)}` : strings.redo;

  return (
    <header className="topbar" data-testid="topbar" data-compact={compact}>
      {compact ? null : (
        <div className="group files" role="group" aria-label={strings.file.group}>
          <FileButtons actions={files} />
          <ExamplesMenu disabled={locked} />
        </div>
      )}
      <div className="group modes" role="group" aria-label={strings.modes}>
        {MODES.map((m) => (
          <button
            key={m}
            data-testid={`mode-${m}`}
            aria-pressed={mode === m}
            data-guide={guideMode === m}
            onClick={() => dispatch({ type: 'setMode', mode: m })}
          >
            {strings.mode[m]}
          </button>
        ))}
      </div>
      <div className="group history">
        <button className="quiet icon" data-testid="undo" title={undoTitle} aria-label={undoTitle} disabled={locked || !history?.canUndo} onClick={() => runHistory('undo')}>
          <Icon name="undo" />
        </button>
        <button className="quiet icon" data-testid="redo" title={redoTitle} aria-label={redoTitle} disabled={locked || !history?.canRedo} onClick={() => runHistory('redo')}>
          <Icon name="redo" />
        </button>
        {compact ? null : <LanguageSwitch />}
        {compact ? null : <SourceLink />}
      </div>
      {compact ? <MoreMenu locked={locked} files={files} /> : null}
      <FileInput actions={files} />
    </header>
  );
}

/** "Altro" on a phone: the examples and the preset views in a sheet under the bar, closed by a tap outside or on a choice. */
function MoreMenu({ locked, files }: { locked: boolean; files: FileActions }) {
  const [open, setOpen] = useState(false);
  const openExample = useOpenExample();
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === 'Escape' : !ref.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener('pointerdown', close);
    window.addEventListener('keydown', close);
    return () => {
      window.removeEventListener('pointerdown', close);
      window.removeEventListener('keydown', close);
    };
  }, [open]);
  return (
    <div className="more" ref={ref}>
      <button className="quiet icon" data-testid="more" title={strings.moreTitle} aria-label={strings.moreTitle} aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name="more" />
      </button>
      {open && (
        <div className="more-sheet" data-testid="more-sheet">
          <p className="more-title">{strings.examples}</p>
          <div className="more-row">
            <button
              data-testid="examples-guide"
              disabled={locked}
              onClick={() => {
                setOpen(false);
                guideStore().open();
              }}
            >
              {strings.guide.open}
            </button>
            {EXAMPLES.map((name) => (
              <button
                key={name}
                data-testid={`examples-${name}`}
                disabled={locked}
                onClick={() => {
                  setOpen(false);
                  openExample(name);
                }}
              >
                {strings.example[name]}
              </button>
            ))}
          </div>
          <p className="more-title">{strings.file.group}</p>
          <div className="more-row">
            <FileButtons actions={files} onPick={() => setOpen(false)} />
          </div>
          <p className="more-title">{strings.views}</p>
          <div className="more-row" role="group" aria-label={strings.views}>
            <ViewButtons onPick={() => setOpen(false)} />
          </div>
          <p className="more-title">{strings.language}</p>
          <div className="more-row">
            <LanguageSwitch />
            <SourceLink />
          </div>
        </div>
      )}
    </div>
  );
}
