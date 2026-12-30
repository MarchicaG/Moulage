# Fuzzing

Property: loading never panics, never hangs, and fails with a typed error. The proptest on mutated
files (`crates/mou-core/tests/file_mutations.rs`, in CI, D110) is the check of every day;
`cargo-fuzz` goes deeper and is run by hand.

Targets (crate `fuzz/`, its own `[workspace]`, outside the stable workspace and every check of
`scripts/check.mjs`):

- `read_project`: `mou_core::file::read_project`, the entry point of the app (envelope, schema,
  migrations, document invariants). Seeds: `tests/golden/*/project.json`, `tests/files/*.json`.
- `parse_answer`: `mou_core::sketch::parse_answer` and `parse_answer_all` (M6 sketch answers).
  Seeds: `tests/sketches/*.json`.
- `plan_sketch`: the whole way of a sketch, `Command::DrawSketch` on an engine with the default body
  (parse, plan, check; the check must end and a refusal must have a problem). Seeds: `tests/sketches/*.json`.
  The proptest `crates/mou-core/tests/sketch_mutations.rs` (200 cases, `PROPTEST_CASES`) mutates the
  seven good sketches and also checks what is accepted on the live engine.

Setup (once): `rustup toolchain install nightly --profile minimal && cargo install cargo-fuzz --locked`.

Run: `node scripts/fuzz.mjs all 600` (seconds per target; copies the seeds into `fuzz/corpus/`,
which is not tracked). One target by hand:
`cd fuzz && cargo +nightly fuzz run read_project -- -max_len=262144 -timeout=10`.
A crash lands in `fuzz/artifacts/<target>/`; reproduce with
`cargo +nightly fuzz run <target> <file>` and turn it into a unit test of the crate.
