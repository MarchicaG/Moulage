import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient } from '../core/fakeClient';
import { setLanguage } from '../i18n';
import { fileName } from './fileLogic';
import { NAME_KEY, garmentName, nameFromFile } from './garmentName';
import { openFile, startNew, startResume } from './fileSession';

class Mem {
  data = new Map<string, string>();
  getItem(k: string) { return this.data.get(k) ?? null; }
  setItem(k: string, v: string) { this.data.set(k, v); }
}

describe('garment name', () => {
  let mem: Mem;
  beforeEach(() => {
    mem = new Mem();
    garmentName.set('', mem);
  });

  it('is shared and notifies readers', () => {
    let n = 0;
    const off = garmentName.subscribe(() => n++);
    garmentName.set('Gonna estiva', mem);
    expect(garmentName.get()).toBe('Gonna estiva');
    expect(n).toBe(1);
    off();
  });

  it('names the saved file', () => {
    garmentName.set('Gonna Estiva', mem);
    expect(fileName(garmentName.get())).toBe('gonna-estiva.mou.json');
    expect(fileName('')).toBe('progetto.mou.json');
  });

  it('is kept beside the work and comes back', () => {
    garmentName.set('Corpetto', mem);
    expect(mem.getItem(NAME_KEY)).toBe('Corpetto');
    garmentName.set('', new Mem());
    garmentName.restore(mem);
    expect(garmentName.get()).toBe('Corpetto');
  });

  it('is proposed from a file name only when empty', () => {
    expect(nameFromFile('gonna-estiva.mou.json')).toBe('gonna estiva');
    garmentName.proposeFrom('gonna-estiva.mou.json', mem);
    expect(garmentName.get()).toBe('gonna estiva');
    garmentName.proposeFrom('altro.mou.json', mem);
    expect(garmentName.get()).toBe('gonna estiva');
  });

  it('is the one of the example opened, in the language in use', () => {
    garmentName.set('La mia gonna', mem);
    garmentName.fromExample('abito-tasche', mem);
    expect(fileName(garmentName.get())).toBe('abito-con-tasche.mou.json');
    setLanguage('en');
    try {
      garmentName.fromExample('abito-monospalla', mem);
      expect(garmentName.get()).toBe('One-shoulder dress');
      expect(fileName(garmentName.get())).toBe('one-shoulder-dress.mou.json');
    } finally {
      setLanguage('it');
    }
    // A file opened after an example is not called like the example, whatever the language now.
    garmentName.proposeFrom('gonna-estiva.mou.json', mem);
    expect(garmentName.get()).toBe('gonna estiva');
  });

  it('is cleared by "Nuovo" and restored by the resume', async () => {
    const client = new FakeClient();
    client.showSampleTable();
    garmentName.set('Camicia', mem);
    await startNew(client);
    expect(garmentName.get()).toBe('');
    mem.setItem(NAME_KEY, 'Camicia');
    startResume(client, '', mem);
    expect(garmentName.get()).toBe('Camicia');
    void openFile;
  });
});
