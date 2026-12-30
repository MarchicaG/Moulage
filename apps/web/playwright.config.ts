import { defineConfig } from '@playwright/test';

const PORT = Number(process.env.MOU_E2E_PORT ?? 4173);
// Headless Chrome is the default; MOU_E2E_HEADED=1 opens a window (fallback if headless has no WebGPU adapter).
const headless = process.env.MOU_E2E_HEADED !== '1';
// The dist is always rebuilt before serving: a stale build must never be tested, and `--only=e2e`
// does not run the `web` step first. The cost is one build (a few seconds with a warm cache).
const baseURL = `http://localhost:${PORT}`;
/** A visitor who chose this language before (`LANGUAGE_KEY` in `src/i18n/pref.ts`). */
const chose = (lang: 'it') => ({ cookies: [], origins: [{ origin: baseURL, localStorage: [{ name: 'moulage.lang.v1', value: lang }] }] });
const command = `npm run build && vite preview --port ${PORT} --strictPort`;

export default defineConfig({
  testDir: './e2e',
  fullyParallel: false,
  workers: 1,
  retries: 0,
  reporter: 'list',
  outputDir: './test-results',
  use: {
    baseURL,
    channel: 'chrome',
    headless,
  },
  // The specs of the features read Italian sentences; `e2e/english/` walks the main paths as a first visit, where no
  // language was chosen: English (M9, T12).
  projects: [
    { name: 'italian', testIgnore: 'english/**', use: { storageState: chose('it') } },
    { name: 'english', testMatch: 'english/**/*.spec.ts' },
  ],
  webServer: { command, url: baseURL, reuseExistingServer: false, timeout: 300_000 },
});
