// Tests for the pure functions of policy.mjs and licenses.mjs: `node --test scripts/checks/policy.test.mjs`.
import test from 'node:test';
import assert from 'node:assert/strict';
import { layeringErrors, unsafeFileErrors, stripRust } from './policy.mjs';
import { classify } from '../lib/licenses.mjs';

const pkg = (name, ...deps) => ({ name, dependencies: deps.map((d) => ({ name: d })) });

test('layering: downward dependencies pass', () => {
  assert.deepEqual(layeringErrors([pkg('mou-math'), pkg('mou-mesh', 'mou-math'), pkg('mou-core', 'mou-render', 'mou-sim', 'serde')]), []);
});

test('layering: upward dependency fails', () => {
  assert.equal(layeringErrors([pkg('mou-math', 'mou-mesh')]).length, 1);
});

test('layering: a dev-dependency on itself passes, a normal one fails', () => {
  const self = (kind) => ({ name: 'mou-mesh', dependencies: [{ name: 'mou-math', kind: null }, { name: 'mou-mesh', kind }] });
  assert.deepEqual(layeringErrors([self('dev')]), []);
  assert.equal(layeringErrors([self(null)]).length, 1);
  assert.equal(layeringErrors([self('build')]).length, 1);
});

test('layering: render and sim must not meet', () => {
  assert.ok(layeringErrors([pkg('mou-render', 'mou-sim')]).length >= 1);
});

test('layering: unknown mou- crate fails', () => {
  assert.equal(layeringErrors([pkg('mou-new')]).length, 1);
});

test('layering: member without the mou- prefix fails, mou-benches is allowed', () => {
  assert.equal(layeringErrors([pkg('helper', 'mou-core')]).length, 1);
  assert.deepEqual(layeringErrors([pkg('mou-benches', 'mou-core')]), []);
});

test('unsafe: keyword in code is reported', () => {
  assert.equal(unsafeFileErrors('a.rs', 'fn f() { unsafe { g() } }').length, 1);
});

test('unsafe: comments and strings are ignored', () => {
  assert.deepEqual(unsafeFileErrors('a.rs', '// unsafe\n/* unsafe /* nested unsafe */ unsafe */\nconst S: &str = "unsafe \\" unsafe";'), []);
});

test('unsafe: a quote char literal does not desynchronise the scanner', () => {
  assert.equal(unsafeFileErrors('a.rs', "const Q: char = '\"';\nfn f() { unsafe { g() } }").length, 1);
});

test('unsafe: raw strings are skipped and code after them is scanned', () => {
  assert.deepEqual(unsafeFileErrors('a.rs', 'const S: &str = r#"unsafe " still string"#;'), []);
  assert.equal(unsafeFileErrors('a.rs', 'const S: &str = r##"a"#b"##;\nfn f() { unsafe { g() } }').length, 1);
});

test('unsafe: lifetimes are not char literals', () => {
  assert.equal(unsafeFileErrors('a.rs', "fn f<'a>(x: &'a u8) { unsafe { g() } }").length, 1);
});

test('unsafe: lint attributes that relax unsafe_code are reported', () => {
  assert.equal(unsafeFileErrors('a.rs', '#![allow(unsafe_code)]').length, 1);
  assert.equal(unsafeFileErrors('a.rs', '#[expect( unsafe_code )]\nfn f() {}').length, 1);
});

test('stripRust keeps code and drops literals', () => {
  assert.equal(stripRust('let a = "x"; // c\nlet b = 1;'), 'let a = ""; \nlet b = 1;');
});

test('license: GPL never leaves fail', () => {
  assert.equal(classify('GPL-3.0-only AND CC-BY-4.0'), 'fail');
  assert.equal(classify('CC-BY-4.0 AND GPL-3.0'), 'fail');
  assert.equal(classify('MIT OR GPL-3.0'), 'ok');
  assert.equal(classify('MPL-2.0'), 'warn');
  assert.equal(classify('MIT'), 'ok');
  assert.equal(classify(''), 'unknown');
});
