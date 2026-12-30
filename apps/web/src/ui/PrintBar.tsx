import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import type { Paper } from '../generated';
import { useClient, useCoreSlice } from '../core/react';
import { NAME_MAX, garmentName, useGarmentName } from './garmentName';
import { useGestureLocked } from './gestureLock';
import { Icon } from './Icon';
import { strings } from '../strings';
import { foldEdgeToFix } from './patternLogic';
import { SewCentre } from './SewCentre';
import { useSizeCheck } from './useSizeCheck';
import { sizeSentence } from './readyLogic';
import { PrintController, chosenSizes, isPdfPath, withSavedPath, sizeChoosable, apartFrom, extrasThatGo, toggleExtra, selectEdge, refusalText, sheetsText, coverText, warningLines, type PrintMessage } from './printLogic';

const PAPERS: readonly Paper[] = ['a4', 'a0'];

/**
 * "Stampa" under the table of the Cartamodello mode: a bar, not a dialog. Opening it puts the
 * sheets on the table (`previewPrint`); closing it takes them away. The paper, the name of the
 * garment and "Scarica il PDF" are all in it.
 *
 * Closed it is only the "Stampa" button, on the line over the table (`buttonSlot`).
 *
 * On a phone (`compact`) the closed bar is only the "Stampa" button, which sits in the bottom row of
 * the table; the open one is a sheet under the table (`sheetSlot`: the table shrinks, it is not covered),
 * with the paper on top, the warnings in the middle (they scroll) and the name and "Scarica il PDF" at the bottom.
 * `asks` grows by one each time the print is asked from elsewhere (the body, on a phone).
 */
export function PrintBar({ compact = false, sheetSlot = null, buttonSlot = null, asks = 0 }: { compact?: boolean; sheetSlot?: HTMLElement | null; buttonSlot?: HTMLElement | null; asks?: number } = {}) {
  const client = useClient();
  const locked = useGestureLocked();
  const pattern = useCoreSlice('pattern');
  const pages = pattern?.pages ?? null;
  const pieces = useCoreSlice('pieces')?.pieces ?? [];
  const [open, setOpen] = useState(false);
  const [paper, setPaper] = useState<Paper>('a4');
  const title = useGarmentName();
  const [message, setMessage] = useState<PrintMessage | null>(null);
  // The first tap on "Scarica comunque" only asks; the second downloads.
  const [armed, setArmed] = useState(false);
  // The other sizes on the same sheets (none by default: the print is the one of today).
  const avatar = useCoreSlice('avatar');
  const checks = useCoreSlice('sizes');
  const current = avatar?.size ?? null;
  const [extra, setExtra] = useState<number[]>([]);
  const extras = extrasThatGo(checks, extra, current);
  const sizes = chosenSizes(current, extras);
  const nested = sizes.length > 1;
  const controller = useRef<PrintController | null>(null);
  // The check at every size is asked while the bar is open.
  useSizeCheck(open);

  useEffect(() => {
    const c = new PrintController(client, setMessage);
    controller.current = c;
    // The desktop shell tells where it saved the file.
    const onSaved = (e: Event) => {
      const path = (e as CustomEvent<unknown>).detail;
      if (typeof path === 'string' && isPdfPath(path)) setMessage((prev) => withSavedPath(prev, path));
    };
    window.addEventListener('mou:saved', onSaved);
    return () => {
      window.removeEventListener('mou:saved', onSaved);
      c.close();
      c.dispose();
      controller.current = null;
    };
  }, [client]);

  // The pages are counted with the sizes chosen.
  const chosen = sizes.join();
  useEffect(() => controller.current?.count(chosen === '' ? [] : chosen.split(',').map(Number)), [client, chosen]);

  // "PDF ready" is said of the garment that was printed: one step of the history later, or with other sizes, it is not
  // this one any more.
  const history = useCoreSlice('history');
  const step = history?.step ?? 0;
  const loaded = history?.loaded ?? 0;
  useEffect(() => setMessage(null), [step, loaded, chosen]);
  // Another garment (an example, a file, "Nuovo"): the bar closes, and the sizes chosen were those of the one before.
  const shown = useRef(loaded);
  useEffect(() => {
    if (shown.current === loaded) return;
    shown.current = loaded;
    controller.current?.close();
    setOpen(false);
    setExtra([]);
  }, [loaded]);

  const lines = warningLines(pages?.warnings ?? [], pieces);
  const warnings = lines.filter((w) => !w.note);
  const notes = lines.filter((w) => w.note);
  const signature = warnings.map((w) => w.text).join('|');
  // Another list of warnings, another paper or a closed bar: the question starts again.
  useEffect(() => setArmed(false), [signature, paper, open]);

  // A hem that does not fit is a problem of one piece: it is the one to look at.
  const blockedPiece = open && (pages?.blocked?.type === 'hemRefused' || pages?.blocked?.type === 'notOnFold') ? pages.blocked.piece : null;
  // A piece that cannot lie on the fold: its centre edge is selected too, with the chips to change it.
  const foldEdge = open && pages?.blocked?.type === 'notOnFold' ? foldEdgeToFix(pattern?.pieces.find((p) => p.id === blockedPiece))?.curve : undefined;
  useEffect(() => {
    if (blockedPiece === null) return;
    if (foldEdge === undefined) client.dispatch({ type: 'selectPiece', id: blockedPiece });
    else selectEdge(client, blockedPiece, foldEdge);
  }, [client, blockedPiece, foldEdge]);

  const choose = (p: Paper) => {
    if (controller.current?.open(p)) setPaper(p);
  };
  const toggle = () => {
    if (open) {
      controller.current?.close();
      setOpen(false);
    } else if (controller.current?.open(paper)) setOpen(true);
  };

  // Asked from elsewhere: only a new ask opens it, not the one a page mounted again still holds.
  const heard = useRef(asks);
  useEffect(() => {
    if (heard.current === asks) return;
    heard.current = asks;
    if (controller.current?.open(paper)) setOpen(true);
  }, [asks, paper]);

  if (!open && compact)
    return (
      <button data-testid="print-open" className="print-open-compact primary" disabled={locked} onClick={toggle}>
        {strings.print.open}
      </button>
    );
  if (!open) {
    const button = (
      <button data-testid="print-open" className="primary with-icon" disabled={locked} onClick={toggle}>
        <Icon name="print" />
        {strings.print.open}
      </button>
    );
    return buttonSlot !== null ? createPortal(button, buttonSlot) : button;
  }

  const blocked = pages?.blocked ?? null;
  const live: PrintMessage | null =
    message ?? (blocked === null ? null : { tone: 'warn', text: refusalText(blocked, pieces) });
  const select = (id: number) => client.dispatch({ type: 'selectPiece', id });
  const anyWarning = blocked === null && warnings.length > 0;
  const sheet = (
    <section className="print" data-open="true" data-compact={compact} data-testid="print-bar" aria-label={strings.print.region}>
      <div className="print-row">
        <div className="group joined" role="group" aria-label={strings.print.paper}>
          {PAPERS.map((p) => (
            <button key={p} className="seg" data-testid={`print-paper-${p}`} aria-pressed={paper === p} disabled={locked} onClick={() => choose(p)}>
              {strings.print[p]}
            </button>
          ))}
        </div>
        <button data-testid="print-close" className="print-close quiet" onClick={toggle}>
          {strings.print.close}
        </button>
      </div>
      <div className="print-scroll">
      <p className="print-explain" data-testid="print-explain">
        {strings.print[paper === 'a4' ? 'a4Explain' : 'a0Explain']}{' '}
        <strong data-testid="print-sheets">{blocked === null ? sheetsText(pages, nested) : ''}</strong>
        {!(nested && paper === 'a4' && pages?.pdf === undefined) && pages !== null && blocked === null && pages.sheets.length > 0 && (
          <span data-testid="print-cover"> {coverText(pages, paper)}</span>
        )}
      </p>
      {current === null && blocked === null && (avatar?.sizes.length ?? 0) > 1 && (
        <p className="print-size-help" data-testid="print-own-measures">
          {strings.print.nested.ownMeasures}
        </p>
      )}
      {current !== null && (avatar?.sizes.length ?? 0) > 1 && (
        <div className="print-sizes" data-testid="print-sizes">
          <p className="print-list-title">{strings.print.nested.title}</p>
          <div className="print-size-chips segments" role="group" aria-label={strings.print.nested.title}>
            {(avatar?.sizes ?? []).map((n) => {
              const isCurrent = n === current;
              const others = sizes.filter((k) => k !== n);
              const choosable = isCurrent || sizeChoosable(checks, n, others);
              const apart = isCurrent ? null : apartFrom(checks, n, others);
              const said = apart === null ? sizeSentence(checks, n) : strings.print.nested.structure(n, apart, null, []);
              return (
                <span key={n} className="size-chip">
                  <button
                    className="chip"
                    data-testid={`print-size-${n}`}
                    aria-pressed={isCurrent || extras.includes(n)}
                    aria-disabled={isCurrent || !choosable}
                    aria-describedby={said === '' ? undefined : `print-size-note-${n}`}
                    data-mark={choosable ? 'ok' : 'blocked'}
                    disabled={locked}
                    onClick={() => {
                      if (isCurrent || !choosable) return;
                      setExtra(toggleExtra(extra, n, current));
                    }}
                  >
                    {n}
                  </button>
                  {said !== '' && (
                    <span id={`print-size-note-${n}`} className="sr-only">
                      {said}
                    </span>
                  )}
                </span>
              );
            })}
          </div>
          {/* On a phone only once there is more than one size: the room is for the table. */}
          {(!compact || nested) && (
            <p className="print-size-help" data-testid="print-size-help">
              {strings.print.nested.help}
            </p>
          )}
        </div>
      )}
      {blocked === null && warnings.length > 0 && (
        <div className="print-warnings" data-testid="print-warnings">
          <p className="print-list-title">{strings.print.warningsTitle}</p>
          <ul>
            {warnings.map((w) => (
              <li key={w.key}>
                <button className="print-warning" data-tone="warn" onClick={() => select(w.piece)}>
                  {w.text}
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {blocked === null && notes.length > 0 && (
        <div className="print-notes" data-testid="print-notes">
          <p className="print-list-title">{strings.print.notesTitle}</p>
          <ul>
            {notes.map((w) => (
              <li key={w.key}>
                <button className="print-warning" data-tone="info" onClick={() => select(w.piece)}>
                  {w.text}
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      </div>
      <div className="print-foot">
      <div className="print-row">
        <label className="print-name">
          <span>{strings.print.name}</span>
          <input
            data-testid="print-title"
            value={title}
            maxLength={NAME_MAX}
            placeholder={strings.print.namePlaceholder}
            onChange={(e) => garmentName.set(e.target.value)}
          />
        </label>
        <button
          data-testid="print-download"
          className="primary"
          disabled={locked}
          data-armed={armed}
          onClick={() => {
            if (anyWarning && !armed) {
              setMessage(null);
              setArmed(true);
              return;
            }
            setArmed(false);
            setMessage(null);
            controller.current?.download(title, sizes);
          }}
        >
          {!anyWarning ? strings.print.download : armed ? strings.print.downloadConfirm : strings.print.downloadAnyway}
        </button>
      </div>
      {armed && message === null && (
        <p className="print-message" data-tone="warn" data-testid="print-confirm" role="status">
          {strings.print.confirm}
        </p>
      )}
      {live !== null && (
        <p className="print-message" data-tone={live.tone} data-testid="print-message" role="status">
          {live.text}
        </p>
      )}
      {message === null && blocked?.type === 'notOnFold' && <SewCentre piece={blocked.piece} where="print" />}
      </div>
    </section>
  );
  return compact && sheetSlot !== null ? createPortal(sheet, sheetSlot) : sheet;
}
