import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test, type Page } from '@playwright/test';
import { anchors, boot, frames, Pen, state } from './helpers';

/** Salva, Apri, Nuovo and the resume of the work (D47), with the core for real. Each test has its own browser, so its own storage. */

async function drawOneLine(page: Page): Promise<void> {
  await page.getByTestId('mode-lines').click();
  await expect.poll(async () => (await state(page)).interaction.mode).toBe('lines');
  const a = await anchors(page);
  const pen = new Pen(await page.context().newCDPSession(page), page);
  const from = { x: (a.neckSideL!.x + a.shoulderL!.x) / 2, y: (a.neckSideL!.y + a.shoulderL!.y) / 2 };
  await pen.stroke(from, { x: a.bustApexL!.x, y: a.waistFront!.y });
  expect((await state(page)).lines.curves).toHaveLength(1);
}

const size = (page: Page) =>
  page.evaluate(() => (window as unknown as { __mouE2E: { state(): { avatar: { size: number | null } } } }).__mouE2E.state().avatar.size);
const curves = async (page: Page) => (await state(page)).lines.curves.length;

test('the work comes back after a reload, and "Nuovo" and "Annulla" go and come', async ({ page }) => {
  const errors = await boot(page);
  await drawOneLine(page);
  // The save waits a moment after the gesture: let it happen before the page goes away.
  await page.waitForTimeout(700);

  await boot(page);
  await expect.poll(() => curves(page)).toBe(1);
  await expect(page.getByTestId('resume-bar')).toContainText('Ripreso da dove eri');

  await page.getByTestId('resume-new').click();
  await expect.poll(() => curves(page)).toBe(0);
  await expect(page.getByTestId('resume-bar')).toHaveCount(0);
  await page.getByTestId('undo').click();
  await expect.poll(() => curves(page)).toBe(1);

  // An example in the address starts from the example, not from the saved work.
  await boot(page, 'e2e=1&esempio=gonna');
  await frames(page, 6);
  await expect(page.getByTestId('resume-bar')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('"Nuovo" in the top bar empties and "Annulla" brings the work back; the body stays', async ({ page }) => {
  await boot(page, 'e2e=1&ripresa=no');
  await expect(page.getByTestId('file-new')).toBeDisabled();
  await page.getByTestId('mode-body').click();
  await drawOneLine(page);
  const before = await size(page);
  await page.getByTestId('file-new').click();
  await expect.poll(() => curves(page)).toBe(0);
  expect(await size(page)).toBe(before);
  await page.getByTestId('undo').click();
  await expect.poll(() => curves(page)).toBe(1);
});

test('"Salva" downloads a project file that "Apri" reads again', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&ripresa=no&esempio=gonna');
  await expect.poll(() => curves(page)).toBeGreaterThan(0);
  const n = await curves(page);

  const [download] = await Promise.all([page.waitForEvent('download'), page.getByTestId('file-save').click()]);
  expect(download.suggestedFilename()).toBe('progetto.mou.json');
  const file = await download.path();
  const text = readFileSync(file, 'utf8');
  expect(text.startsWith('{')).toBe(true);
  expect(text).toContain('"format": "moulage-project"');

  // Another garment, then the saved file: the lines of before are back, and "Annulla" brings the other one.
  await boot(page, 'e2e=1&ripresa=no&esempio=corpetto');
  await expect.poll(() => curves(page)).not.toBe(n);
  const other = await curves(page);
  await page.getByTestId('file-input').setInputFiles({ name: 'gonna.mou.json', mimeType: 'application/json', buffer: Buffer.from(text) });
  await expect.poll(() => curves(page)).toBe(n);
  await expect(page.getByTestId('toasts')).toContainText('Annulla');
  await page.getByTestId('undo').click();
  await expect.poll(() => curves(page)).toBe(other);
  expect(errors).toEqual([]);
});

test('a project file dropped on the page opens as one step of "Annulla", a bad one says why', async ({ page }) => {
  const errors = await boot(page, 'e2e=1&ripresa=no&esempio=gonna');
  await expect.poll(() => curves(page)).toBeGreaterThan(0);
  const n = await curves(page);
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByTestId('file-save').click()]);
  const text = readFileSync(await download.path(), 'utf8');

  await boot(page, 'e2e=1&ripresa=no&esempio=corpetto');
  await expect.poll(() => curves(page)).not.toBe(n);
  const other = await curves(page);
  const drop = (name: string, body: string) =>
    page.evaluate(
      ([fileName, content]) => {
        const dt = new DataTransfer();
        dt.items.add(new File([content!], fileName!, { type: 'application/json' }));
        window.dispatchEvent(new DragEvent('dragover', { dataTransfer: dt, bubbles: true, cancelable: true }));
        window.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true }));
      },
      [name, body],
    );
  await drop('gonna.mou.json', text);
  await expect.poll(() => curves(page)).toBe(n);
  await expect(page.getByTestId('toasts')).toContainText('Annulla');
  await page.getByTestId('undo').click();
  await expect.poll(() => curves(page)).toBe(other);

  await drop('x.mou.json', '{"hello":1}');
  await expect(page.getByTestId('toasts')).toContainText('Questo file non è un progetto di Moulage.');
  expect(await curves(page)).toBe(other);
  // A browser has no file to rewrite: the top bar shows none.
  await expect(page.getByTestId('file-current')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('a broken or foreign file says why and leaves the document as it was', async ({ page }) => {
  await boot(page, 'e2e=1&ripresa=no&esempio=gonna');
  await expect.poll(() => curves(page)).toBeGreaterThan(0);
  const n = await curves(page);
  const input = page.getByTestId('file-input');
  const toasts = page.getByTestId('toasts');
  const cases: [string, string, string][] = [
    ['{"hello":1}', 'Questo file non è un progetto di Moulage.', 'a.json'],
    ['not json at all', 'Questo file non è un progetto di Moulage.', 'b.json'],
    ['{"format":"moulage-project","schema":99,"body":{},"document":{}}', 'versione più nuova', 'c.mou.json'],
    ['{"format":"moulage-project","schema":1,"body":{"base":1,"topology":"0000000000000000"},"document":{}}', 'altro manichino', 'd.mou.json'],
    ['{"format":"moulage-project","schema":1,"document":{}}', 'rovinato', 'e.mou.json'],
  ];
  for (const [body, words, name] of cases) {
    await input.setInputFiles({ name, mimeType: 'application/json', buffer: Buffer.from(body) });
    await expect(toasts).toContainText(words);
    expect(await curves(page)).toBe(n);
  }
});

test('a saved work the core refuses does not stop the start', async ({ page }) => {
  await page.addInitScript(() => {
    if (!sessionStorage.getItem('seeded')) {
      sessionStorage.setItem('seeded', '1');
      localStorage.setItem('moulage.work.v1', '{"format":"moulage-project","schema":99,"body":{},"document":{}}');
    }
  });
  const errors = await boot(page);
  await expect(page.getByTestId('toasts')).toContainText('si riparte da vuoto');
  expect(await curves(page)).toBe(0);
  await expect(page.getByTestId('resume-bar')).toHaveCount(0);
  expect(errors.filter((e) => !e.includes('invalidDocument'))).toEqual([]);
});

test('on a phone "Salva", "Apri" and "Nuovo" are in the menu, and the bar stays on one row', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await boot(page, 'e2e=1&ripresa=no');
  const bar = page.getByTestId('topbar');
  const h = (await bar.boundingBox())!.height;
  await expect(page.getByTestId('file-save')).toHaveCount(0);
  await page.getByTestId('more').click();
  await expect(page.getByTestId('file-save')).toBeVisible();
  await expect(page.getByTestId('file-open')).toBeVisible();
  await expect(page.getByTestId('file-new')).toBeVisible();
  expect((await bar.boundingBox())!.height).toBe(h);
});

// Pictures to look at: `MOU_SCREENSHOTS=1 npx playwright test e2e/file.spec.ts -g schermate`.
test('schermate: file buttons and the resume line', async ({ page }) => {
  test.skip(process.env.MOU_SCREENSHOTS !== '1', 'screenshots only on request');
  const dir = process.env.MOU_SCREENSHOT_DIR ?? path.join(path.dirname(fileURLToPath(import.meta.url)), '../../../out/prove/M3-a/schermate');
  await page.setViewportSize({ width: 1440, height: 900 });
  await boot(page, 'e2e=1&esempio=corpetto');
  await expect.poll(() => curves(page)).toBeGreaterThan(0);
  await page.waitForTimeout(700);
  await page.screenshot({ path: path.join(dir, 'file-barra-desktop.png') });
  await boot(page);
  await expect(page.getByTestId('resume-bar')).toBeVisible();
  await page.screenshot({ path: path.join(dir, 'file-ripresa-desktop.png') });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByTestId('more').click();
  await page.screenshot({ path: path.join(dir, 'file-menu-telefono.png') });
  await page.getByTestId('more').click();
  await page.screenshot({ path: path.join(dir, 'file-ripresa-telefono.png') });
});

test('the name of the garment names the saved file, survives a reload and "Nuovo" clears it', async ({ page }) => {
  const errors = await boot(page);
  await drawOneLine(page);
  await page.getByTestId('mode-pattern').click();
  await page.getByTestId('print-open').click();
  await page.getByTestId('print-title').fill('Gonna Estiva');
  await expect(page.getByTestId('file-name')).toHaveValue('Gonna Estiva');
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByTestId('file-save').click()]);
  expect(download.suggestedFilename()).toBe('gonna-estiva.mou.json');
  await page.waitForTimeout(700);

  await boot(page);
  await expect(page.getByTestId('file-name')).toHaveValue('Gonna Estiva');

  await expect.poll(() => curves(page)).toBeGreaterThan(0);
  await page.getByTestId('file-new').click();
  await expect(page.getByTestId('file-name')).toHaveValue('');
  expect(errors).toEqual([]);
});

test('"Salva" does not rewrite the file of before with an example (a shell that remembers its writes)', async ({ page }) => {
  // The page takes this for the desktop shell: it only has to answer the two file commands.
  await page.addInitScript(() => {
    const saves: { path: string | null; name: string }[] = [];
    (window as unknown as Record<string, unknown>).__saves = saves;
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
      invoke: (cmd: string, args: { path: string | null; name: string }) => {
        if (cmd !== 'file_save') return Promise.resolve(null);
        saves.push({ path: args.path, name: args.name });
        return Promise.resolve(args.path ?? '/home/u/vestito.mou.json');
      },
    };
  });
  const saves = () => page.evaluate(() => (window as unknown as { __saves: { path: string | null }[] }).__saves.map((s) => s.path));
  const errors = await boot(page, 'e2e=1&ripresa=no&esempio=corpetto');
  await expect.poll(() => curves(page)).toBeGreaterThan(0);
  await page.getByTestId('file-save').click();
  await expect(page.getByTestId('file-current')).toContainText('vestito.mou.json');
  expect(await saves()).toEqual([null]);

  await page.getByTestId('examples').click();
  await page.getByTestId('examples-gonna').click();
  await expect(page.getByTestId('file-current')).toHaveCount(0);
  await page.getByTestId('file-save').click();
  await expect.poll(saves).toEqual([null, null]); // asked where again: the first file is not touched
  expect(errors).toEqual([]);
});

test('the example that is already the garment shown changes nothing: the file stays tied and Salva writes the same document', async ({ page }) => {
  await page.addInitScript(() => {
    const saves: { path: string | null; bytes: string }[] = [];
    (window as unknown as Record<string, unknown>).__saves = saves;
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
      invoke: (cmd: string, args: { path: string | null; bytes: string }) => {
        if (cmd !== 'file_save') return Promise.resolve(null);
        saves.push({ path: args.path, bytes: args.bytes });
        return Promise.resolve(args.path ?? '/home/u/gonna.mou.json');
      },
    };
  });
  const saves = () => page.evaluate(() => (window as unknown as { __saves: { path: string | null; bytes: string }[] }).__saves);
  const history = async () => (await state(page)).history;
  const errors = await boot(page, 'e2e=1&ripresa=no&esempio=gonna');
  await expect.poll(() => curves(page)).toBeGreaterThan(0);
  await page.getByTestId('size-38').click();
  await expect.poll(() => size(page)).toBe(38);
  await page.getByTestId('file-save').click();
  await expect(page.getByTestId('file-current')).toContainText('gonna.mou.json');
  const loaded = (await history())!.loaded;

  // The example opened over the same garment: the core makes no step (the example keeps the body, size 38 included).
  await page.getByTestId('examples').click();
  await page.getByTestId('examples-gonna').click();
  await page.waitForTimeout(500);
  expect((await history())!.loaded).toBe(loaded);
  expect(await size(page)).toBe(38);
  await page.getByTestId('file-save').click();
  await expect.poll(async () => (await saves()).length).toBe(2);
  const s = await saves();
  expect(s[1]!.path).toBe('/home/u/gonna.mou.json');
  expect(s[1]!.bytes, 'the same document, byte for byte').toBe(s[0]!.bytes);
  expect(errors).toEqual([]);
});
