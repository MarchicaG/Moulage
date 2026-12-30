import { describe, expect, it } from 'vitest';
import { shortcutOf, type KeyEventLike } from './keyboard';

const key = (k: string, extra: Partial<KeyEventLike> = {}): KeyEventLike => ({
  key: k,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
  repeat: false,
  ...extra,
});

describe('shortcutOf', () => {
  it('Cmd/Ctrl+Z undoes, with Shift redoes, Ctrl+Y redoes', () => {
    expect(shortcutOf(key('z', { metaKey: true }))).toBe('undo');
    expect(shortcutOf(key('z', { ctrlKey: true }))).toBe('undo');
    expect(shortcutOf(key('Z', { metaKey: true, shiftKey: true }))).toBe('redo');
    expect(shortcutOf(key('y', { ctrlKey: true }))).toBe('redo');
  });

  it('Delete and Backspace delete, Esc escapes, P toggles the timings', () => {
    expect(shortcutOf(key('Delete'))).toBe('delete');
    expect(shortcutOf(key('Backspace'))).toBe('delete');
    expect(shortcutOf(key('Escape'))).toBe('escape');
    expect(shortcutOf(key('p'))).toBe('perf');
    expect(shortcutOf(key('p', { repeat: true }))).toBeNull();
  });

  it('other keys and modified keys are not shortcuts', () => {
    expect(shortcutOf(key('a'))).toBeNull();
    expect(shortcutOf(key('p', { ctrlKey: true }))).toBeNull();
    expect(shortcutOf(key('Delete', { shiftKey: true }))).toBeNull();
    expect(shortcutOf(key('z'))).toBeNull();
  });
});
