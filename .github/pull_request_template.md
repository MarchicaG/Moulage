**What changes for the user**

**How it was checked** (which of `node scripts/check.mjs` steps or commands you ran, and which you did not)

- [ ] `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace` (or the tests of the crates touched: say which)
- [ ] `npm --prefix apps/web run build`, if the interface or `mou-wasm` changed
- [ ] The reference garments in `tests/golden/` did not change, or the change is explained
- [ ] One subject; small commits in English

- [ ] I have read [CLA.md](https://github.com/MarchicaG/Moulage/blob/main/CLA.md) and agree to it for this contribution, which is my own work
