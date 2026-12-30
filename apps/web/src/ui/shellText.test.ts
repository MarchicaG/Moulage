import { afterEach, describe, expect, it } from 'vitest';
import { exampleFromUrl } from '../core/examples';
import { pdfFileName } from '../core/download';
import { catalog, setLanguage } from '../i18n';
import { SHELL_ERROR_KINDS, asShellError } from './fileLogic';
import { dialogLabels, shellErrorText, type ShellTextKind } from './shellText';

afterEach(() => setLanguage('it'));

describe('the words of the desktop shell', () => {
  it('has a sentence for every kind of the shell in both languages, with the file named', () => {
    const kinds = Object.keys(catalog.it.shell.error) as ShellTextKind[];
    for (const kind of SHELL_ERROR_KINDS) expect(kinds).toContain(kind);
    for (const kind of kinds) {
      setLanguage('it');
      const it = shellErrorText(kind, 'gonna.mou.json', 'x');
      setLanguage('en');
      expect(shellErrorText(kind, 'gonna.mou.json', 'x'), kind).not.toBe(it);
    }
    expect(shellErrorText('not_writable', 'a.json')).toBe('Moulage cannot write in this folder (“a.json”): choose another place.');
    expect(shellErrorText('io', 'a.json', 'disk full')).toBe('Disk error with “a.json”: disk full.');
    setLanguage('it');
    expect(shellErrorText('not_writable', 'a.json')).toBe('Non posso scrivere in questa cartella («a.json»): scegli un altro posto.');
  });

  it('an error as the shell sends it is said in the current language', () => {
    const gone = { kind: 'gone', name: 'a.mou.json', detail: '' };
    expect(asShellError(gone)).toEqual({ kind: 'gone', message: 'Il file o la cartella di «a.mou.json» non esiste più.' });
    setLanguage('en');
    expect(asShellError(gone)).toEqual({ kind: 'gone', message: 'The file “a.mou.json” or its folder is no longer there.' });
    expect(asShellError({ kind: 'not_a_project', name: '', detail: '' }).message).toBe('This file is not a Moulage project.');
  });

  it('names the dialogs in the current language', () => {
    expect(dialogLabels('open')).toEqual({ title: 'Apri un capo', filter: 'Progetto Moulage' });
    setLanguage('en');
    expect(dialogLabels('open')).toEqual({ title: 'Open a garment', filter: 'Moulage project' });
    expect(dialogLabels('savePdf')).toEqual({ title: 'Save the pattern', filter: 'PDF' });
  });
});

describe('names and addresses', () => {
  it('names a PDF without a title or a size in the current language', () => {
    expect(pdfFileName(null, null, 'a4')).toBe('cartamodello-su-misura-a4.pdf');
    setLanguage('en');
    expect(pdfFileName(null, null, 'a4')).toBe('pattern-made-to-measure-a4.pdf');
    expect(pdfFileName('Gonna', 44, 'a0')).toBe('gonna-44-a0.pdf');
  });

  it('opens an example with either word in the address', () => {
    expect(exampleFromUrl('?example=gonna')).toBe('gonna');
    expect(exampleFromUrl('?esempio=corpetto')).toBe('corpetto');
    expect(exampleFromUrl('?example=skirt&esempio=corpetto')).toBe('corpetto');
    expect(exampleFromUrl('?example=skirt')).toBeNull();
  });
});
