# Benchmark baselines

One file per machine: `<key>.json`, where the key is derived from CPU model, OS and architecture
(for example `apple-m6-macos-arm64`), never from host or user names.

- `node scripts/check.mjs --only=bench` fails if the lower bound of the confidence interval of a
  new median exceeds the baseline median by more than 10% (after one re-run of the benchmark).
  An improvement beyond 10% only warns: update the baseline, or a return to the old value would
  go unnoticed.
- `node scripts/check.mjs --update-baseline` rewrites the file for the current machine.
  Commit it on its own and say why in the message; the reviewer checks that the reason is there.
- Without a baseline for the machine only the absolute budgets in `../budgets.json` apply
  (a failure under `--strict`). With `--ci` baselines are ignored.
- GPU timings have only the absolute budget until M4.
