import { exists } from '../lib/env.mjs';

export default function clippy(ctx) {
  ctx.sh('cargo', ['clippy', '--workspace', '--all-targets', '--', '-D', 'warnings']);
  ctx.sh('cargo', ['clippy', '-p', 'mou-wasm', '--target', 'wasm32-unknown-unknown', '--', '-D', 'warnings']);
  if (exists('apps', 'desktop', 'src-tauri', 'Cargo.toml')) {
    ctx.sh('cargo', [
      'clippy', '--manifest-path', 'apps/desktop/src-tauri/Cargo.toml', '--all-targets', '--', '-D', 'warnings',
    ]);
  }
  return ctx.result();
}
