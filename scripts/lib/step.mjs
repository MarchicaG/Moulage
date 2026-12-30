// Context handed to every check: run commands with logging, collect failures.
import { run, logged, tail } from './run.mjs';
import { root } from './env.mjs';

/**
 * A step context. `sh` runs a command and records a failure (with the output tail)
 * if it exits non-zero; `result()` turns the record into a step result.
 */
export function makeCtx(name, opts) {
  const failures = [];
  const warnings = [];
  const notes = [];
  const ctx = {
    name,
    opts,
    root,
    sh(cmd, args = [], o = {}) {
      const res = logged(name, run(cmd, args, o));
      if (!res.ok) {
        failures.push(
          res.missing ? `command not found: ${cmd}` : `${res.shown} (exit ${res.code})\n${tail(res.out)}`,
        );
      }
      return res;
    },
    fail: (msg) => failures.push(msg),
    warn: (msg) => warnings.push(msg),
    note: (msg) => notes.push(msg),
    get failed() {
      return failures.length > 0;
    },
    result() {
      return {
        status: failures.length ? 'fail' : 'pass',
        failures,
        warnings,
        note: notes.join('; '),
      };
    },
  };
  return ctx;
}

export const skip = (note) => ({ status: 'skip', failures: [], warnings: [], note });
