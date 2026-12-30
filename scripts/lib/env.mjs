// Shared paths and environment for the verification scripts.
import path from 'node:path';
import os from 'node:os';
import fs from 'node:fs';
import { fileURLToPath } from 'node:url';

export const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
export const reportDir = path.join(root, 'target', 'mou-check');

const sep = process.platform === 'win32' ? ';' : ':';
const cargoBin = path.join(os.homedir(), '.cargo', 'bin');

/** Environment for child processes, with `$HOME/.cargo/bin` first on PATH. */
export function childEnv(extra = {}) {
  const pathKey = Object.keys(process.env).find((k) => k.toLowerCase() === 'path') ?? 'PATH';
  return { ...process.env, [pathKey]: `${cargoBin}${sep}${process.env[pathKey] ?? ''}`, ...extra };
}

export const exists = (...p) => fs.existsSync(path.join(root, ...p));
export const readText = (...p) => fs.readFileSync(path.join(root, ...p), 'utf8');
