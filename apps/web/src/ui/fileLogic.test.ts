import { describe, expect, it } from 'vitest';
import type { AvatarView, HistoryView, LinesView, PiecesView } from '../generated';
import {
  EMPTY_DOCUMENT,
  LINK_KEY,
  isUnsaved,
  replacedNotice,
  readLink,
  writeLink,
  mirrorOffFromUrl,
  WORK_KEY,
  canStartNew,
  displayName,
  documentParts,
  fileName,
  hemsNoticeDue,
  readWork,
  refusalText,
  resumeAllowed,
  shouldAutosave,
  writeWork,
  type DocumentParts,
  type WorkStorage,
} from './fileLogic';

const parts = (): DocumentParts => ({
  history: { canUndo: false } as HistoryView,
  avatar: {} as AvatarView,
  lines: { curves: [] } as unknown as LinesView,
  pieces: { pieces: [] } as unknown as PiecesView,
});
const idle = { gestureActive: false };

describe('file names', () => {
  it('uses the name of the garment without spaces or accents, or "progetto"', () => {
    expect(fileName(null)).toBe('progetto.mou.json');
    expect(fileName('')).toBe('progetto.mou.json');
    expect(fileName('  !! ')).toBe('progetto.mou.json');
    expect(fileName('Gonna Più Lunga')).toBe('gonna-piu-lunga.mou.json');
  });
  it('shows a picked file without its extension', () => {
    expect(displayName('gonna.mou.json')).toBe('gonna');
    expect(displayName('altro.json')).toBe('altro');
    expect(displayName('senza')).toBe('senza');
  });
});

describe('refusals', () => {
  it('has a sentence for each reason', () => {
    expect(refusalText({ type: 'notAProject' })).toBe('Questo file non è un progetto di Moulage.');
    expect(refusalText({ type: 'newer', schema: 9 })).toContain('versione più nuova');
    expect(refusalText({ type: 'otherBody' })).toContain('altro manichino');
    expect(refusalText({ type: 'invalid' })).toContain('rimasto com\'era');
    expect(refusalText({ type: 'tooLarge' })).toContain('troppe linee');
  });
});

describe('autosave', () => {
  it('waits for the end of the gesture and for a change of the document', () => {
    const a = parts();
    expect(shouldAutosave(null, a, idle), 'first state is only a baseline').toBe(false);
    expect(shouldAutosave(a, documentParts(a), idle), 'nothing changed').toBe(false);
    const b = { ...a, lines: { curves: [] } as unknown as LinesView };
    expect(shouldAutosave(a, b, idle)).toBe(true);
    expect(shouldAutosave(a, b, { gestureActive: true }), 'not while dragging').toBe(false);
    expect(shouldAutosave(a, { ...a, history: { canUndo: true } as HistoryView }, idle), 'undo and redo count').toBe(true);
    expect(shouldAutosave(a, { ...a, pieces: { pieces: [] } as unknown as PiecesView }, idle)).toBe(true);
    expect(shouldAutosave(a, { ...a, avatar: {} as AvatarView }, idle)).toBe(true);
  });
});

describe('storage', () => {
  const memory = (): WorkStorage & { data: Map<string, string> } => {
    const data = new Map<string, string>();
    return { data, getItem: (k) => data.get(k) ?? null, setItem: (k, v) => void data.set(k, v) };
  };
  it('keeps the work under a versioned key', () => {
    expect(WORK_KEY).toMatch(/\.v\d+$/);
    const s = memory();
    expect(readWork(s)).toBeNull();
    expect(writeWork(s, '{"a":1}')).toBe(true);
    expect(s.data.get(WORK_KEY)).toBe('{"a":1}');
    expect(readWork(s)).toBe('{"a":1}');
  });
  it('goes on without a storage, a full one or an empty text', () => {
    expect(readWork(null)).toBeNull();
    expect(writeWork(null, 'x')).toBe(false);
    const full: WorkStorage = {
      getItem: () => {
        throw new Error('denied');
      },
      setItem: () => {
        throw new DOMException('full', 'QuotaExceededError');
      },
    };
    expect(readWork(full)).toBeNull();
    expect(writeWork(full, 'x')).toBe(false);
    expect(writeWork(memory(), '')).toBe(false);
    // What is told once is not told where it cannot be remembered.
    const once = memory();
    expect([hemsNoticeDue(once), hemsNoticeDue(once), hemsNoticeDue(null)]).toEqual([true, false, false]);
  });
  it('resumes unless an example or "ripresa=no" is in the address', () => {
    expect(resumeAllowed('')).toBe(true);
    expect(resumeAllowed('?e2e=1')).toBe(true);
    expect(resumeAllowed('?esempio=gonna')).toBe(false);
    expect(resumeAllowed('?e2e=1&ripresa=no')).toBe(false);
  });
});

describe('the mirror at startup', () => {
  it('is off only with ?specchio=0', () => {
    expect(mirrorOffFromUrl('?specchio=0')).toBe(true);
    expect(mirrorOffFromUrl('?e2e=1&specchio=0')).toBe(true);
    expect(mirrorOffFromUrl('?specchio=1')).toBe(false);
    expect(mirrorOffFromUrl('')).toBe(false);
  });
});

describe('new', () => {
  it('is an empty document of the current format, and has something to throw away only with lines or pieces', () => {
    const doc = JSON.parse(EMPTY_DOCUMENT) as { avatar: { base: number }; lines?: unknown; symmetry?: boolean };
    expect(doc.avatar.base).toBe(1);
    expect(doc.lines).toBeUndefined();
    expect(doc.symmetry, 'a new project has the mirror on').toBe(true);
    expect(canStartNew({ curves: [] } as unknown as LinesView, { pieces: [] } as unknown as PiecesView)).toBe(false);
    expect(canStartNew({ curves: [{}] } as unknown as LinesView, { pieces: [] } as unknown as PiecesView)).toBe(true);
  });
});

describe('the not-saved mark', () => {
  it('compares the step with the saved one; with nothing saved only a document with something in it counts', () => {
    expect(isUnsaved(4, 4, false)).toBe(false);
    expect(isUnsaved(4, 5, false)).toBe(true);
    expect(isUnsaved(null, 0, true)).toBe(false);
    expect(isUnsaved(null, 3, false)).toBe(true);
  });

  it('keeps the link between runs and ignores a damaged one', () => {
    const m = new Map<string, string>();
    const st = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
    expect(readLink(st)).toBeNull();
    const link = { path: '/a/b.mou.json', stamp: { modified: '1700000000000000000', len: 9 }, clean: true };
    writeLink(st, link);
    expect(readLink(st)).toEqual(link);
    st.setItem(LINK_KEY, '{"path":3}');
    expect(readLink(st)).toBeNull();
    st.setItem(LINK_KEY, 'not json');
    expect(readLink(st)).toBeNull();
    writeLink(st, link);
    writeLink(st, null);
    expect(readLink(st)).toBeNull();
    expect(readLink(null)).toBeNull();
  });
});

describe('replacedNotice', () => {
  it('says nothing special over an empty document, the way back over a saved one, a button over an unsaved one', () => {
    expect(replacedNotice(true, true, 'p', 'u', 'l')).toEqual({ text: 'p', undo: false });
    expect(replacedNotice(false, false, 'p', 'u', 'l')).toEqual({ text: 'u', undo: false });
    expect(replacedNotice(false, true, 'p', 'u', 'l')).toEqual({ text: 'l', undo: true });
  });
});
