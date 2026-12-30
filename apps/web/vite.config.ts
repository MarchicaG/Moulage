import { defineConfig } from 'vitest/config';
import react from '@vitejs/plugin-react';
import basicSsl from '@vitejs/plugin-basic-ssl';
import { searchForWorkspaceRoot } from 'vite';
import { fileURLToPath } from 'node:url';

// Cross-origin isolation headers: prepared for future WASM threads (plan R1).
const headers = {
  'Cross-Origin-Opener-Policy': 'same-origin',
  'Cross-Origin-Embedder-Policy': 'require-corp',
};

// `vite preview` rejects unknown Host headers. Tunnel hosts are allowed explicitly:
// `.trycloudflare.com` plus the comma-separated names in MOU_ALLOWED_HOSTS.
const allowedHosts = [
  '.trycloudflare.com',
  ...(process.env.MOU_ALLOWED_HOSTS ?? '')
    .split(',')
    .map((h) => h.trim())
    .filter(Boolean),
];

const plugins = [react()];
if (process.env.MOU_HTTPS === '1') plugins.push(basicSsl() as never);

export default defineConfig({
  plugins,
  // The examples are the reference garments of `tests/golden/`, imported as text
  // (`src/core/examples.ts`): the dev server may read them there.
  server: {
    headers,
    fs: { allow: [searchForWorkspaceRoot(process.cwd()), fileURLToPath(new URL('../../tests/golden', import.meta.url))] },
  },
  preview: { headers, allowedHosts },
  // The measurement-only hooks (`__mouE2E.measure`) are compiled in only with MOU_MEASURE=1, as
  // the feature `measure` of the module (`scripts/build-wasm.mjs`, M5-T12).
  define: { __MOU_MEASURE__: JSON.stringify(process.env.MOU_MEASURE === '1') },
  build: { target: 'es2022' },
  test: { environment: 'node', include: ['src/**/*.test.ts'], setupFiles: ['src/i18n/italian.setup.ts'] },
});
