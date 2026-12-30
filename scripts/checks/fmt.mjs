import { exists } from '../lib/env.mjs';

export default function fmt(ctx) {
  ctx.sh('cargo', ['fmt', '--all', '--', '--check']);
  if (exists('apps', 'desktop', 'src-tauri', 'Cargo.toml')) {
    ctx.sh('cargo', ['fmt', '--manifest-path', 'apps/desktop/src-tauri/Cargo.toml', '--', '--check']);
  }
  return ctx.result();
}
