// Child process helper: captures output, keeps a log per step, prints a tail on failure.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { root, reportDir, childEnv } from './env.mjs';

/** Runs a command. Never throws. Returns { ok, code, out, missing }. */
export function run(cmd, args = [], { cwd = root, env = {}, timeout, label } = {}) {
  const shown = label ?? [cmd, ...args].join(' ');
  const r = spawnSync(cmd, args, {
    cwd,
    env: childEnv(env),
    encoding: 'utf8',
    maxBuffer: 256 * 1024 * 1024,
    timeout,
    shell: process.platform === 'win32' && /\.(cmd|bat)$|^npm$|^npx$/.test(cmd),
  });
  const missing = r.error?.code === 'ENOENT';
  const out = `${r.stdout ?? ''}${r.stderr ?? ''}${r.error && !missing ? `\n${r.error.message}` : ''}`;
  return { ok: r.status === 0 && !r.error, code: r.status, out, stdout: r.stdout ?? "", missing, shown };
}

/** True if `cmd --version`-like probe runs. */
export function hasTool(cmd, args = ['--version']) {
  return !run(cmd, args).missing;
}

/** Appends a command and its output to the step log; returns the result. */
export function logged(step, res) {
  fs.mkdirSync(path.join(reportDir, 'logs'), { recursive: true });
  fs.appendFileSync(
    path.join(reportDir, 'logs', `${step}.log`),
    `$ ${res.shown}\n${res.out}\n[exit ${res.code}]\n\n`,
  );
  return res;
}

export function tail(text, lines = 40) {
  const l = text.trimEnd().split('\n');
  return l.slice(-lines).join('\n');
}
