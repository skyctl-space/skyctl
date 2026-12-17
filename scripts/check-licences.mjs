// Fails closed on licences (docs/project/development.md, Licences). Policy: scripts/licences.json.
//   (a) every Rust dependency (cargo metadata) has a licence expression the allow-list satisfies, or an exception for that package AND that text
//   (b) every npm production dependency of web/ (package-lock.json, entries that are not dev) likewise
//   (c) every tracked file under crates/*/data, vendor/ and web/public/devices (the product photos) is covered by an entry of "data" (a file or a folder) with a licence and a source,
//       and every library of vendor/sdk-manifest.json names its vendor, version, source, sha256 and licence
// An unknown licence, a missing licence field, an unlisted data file or an entry that points at nothing FAILS.
//   node scripts/check-licences.mjs              check this tree (needs cargo)
//   node scripts/check-licences.mjs --self-test  check the checker against bad fixtures (no cargo, no tree)
import { readFileSync, existsSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');

// ---- SPDX expressions: OR (any), AND (all), WITH exception, parentheses; "/" means OR (old Cargo style) ----
function tokens(s) {
  return s.replace(/\//g, ' OR ').replace(/\(/g, ' ( ').replace(/\)/g, ' ) ').split(/\s+/).filter(Boolean);
}
// returns true when the expression is allowed; throws on a syntax it cannot read (which fails closed)
export function allowed(expr, policy) {
  const t = tokens(expr);
  let i = 0;
  const allow = new Set(policy.allow);
  const withOk = new Set(policy.allow_with ?? []);
  const atom = () => {
    const x = t[i++];
    if (x === undefined) throw new Error('unexpected end');
    if (x === '(') { const v = or(); if (t[i++] !== ')') throw new Error('missing )'); return v; }
    if (x === ')' || x === 'OR' || x === 'AND' || x === 'WITH') throw new Error(`unexpected ${x}`);
    const id = x.replace(/\+$/, '');
    let ok = allow.has(id);
    if (t[i] === 'WITH') { i++; const ex = t[i++]; ok = ok && withOk.has(ex); }
    return ok;
  };
  const and = () => { let v = atom(); while (t[i] === 'AND') { i++; const r = atom(); v = v && r; } return v; };
  const or = () => { let v = and(); while (t[i] === 'OR') { i++; const r = and(); v = v || r; } return v; };
  const v = or();
  if (i !== t.length) throw new Error(`unexpected ${t[i]}`);
  return v;
}

function judge(kind, name, version, expr, policy, out) {
  const label = `${kind} ${name} ${version}`;
  if (!expr || typeof expr !== 'string' || !expr.trim()) {
    const ex = (policy.exceptions[kind] ?? []).find((e) => e.name === name && e.licence === '(none)');
    if (ex) return note(ex, label, out);
    out.fail.push(`${label}: no licence field. Add the licence by hand to an exception (licence "(none)") only after reading its source.`);
    return;
  }
  let ok = false;
  try { ok = allowed(expr, policy); } catch (e) { out.fail.push(`${label}: licence "${expr}" cannot be read (${e.message})`); return; }
  if (ok) return;
  const ex = (policy.exceptions[kind] ?? []).find((e) => e.name === name && e.licence === expr);
  if (ex) return note(ex, label, out);
  out.fail.push(`${label}: licence "${expr}" is not on the allow-list and has no exception for exactly this text in scripts/licences.json`);
}
function note(ex, label, out) {
  if (!ex.reason) out.fail.push(`${label}: its exception has no reason`);
  else if (ex.status === 'needs-owner-decision') out.warn.push(`${label}: "${ex.licence}" needs-owner-decision: ${ex.reason}`);
}

export function checkRust(meta, policy, out) {
  for (const p of meta.packages) judge('rust', p.name, p.version, p.license, policy, out);
}
export function checkNpm(lock, policy, out) {
  for (const [path, p] of Object.entries(lock.packages ?? {})) {
    if (!path || p.dev || p.devOptional && !p.optional) continue; // the root and the dev-only packages (not shipped)
    const name = p.name ?? path.replace(/^.*node_modules\//, '');
    judge('npm', name, p.version ?? '', typeof p.license === 'string' ? p.license : p.license?.type, policy, out);
  }
}
export function checkData(files, policy, sdk, exists, out) {
  const entries = policy.data ?? [];
  for (const e of entries) {
    if (!e.path || !e.licence || !e.source) out.fail.push(`data entry ${JSON.stringify(e.path)}: needs path, licence and source`);
    else if (!exists(e.path)) out.fail.push(`data entry ${e.path}: points at nothing (remove it)`);
    else if (e.status === 'needs-owner-decision') out.warn.push(`data ${e.path} needs-owner-decision: ${e.source}`);
  }
  const covers = (e, f) => f === e.path || f.startsWith(e.path.replace(/\/$/, '') + '/');
  for (const f of files) {
    const inData = /^crates\/[^/]+\/data\//.test(f) && !/(^|\/)(README|NOTICE)[^/]*$/i.test(f);
    const inVendor = f.startsWith('vendor/') || f.startsWith('web/public/devices/');
    if (!inData && !inVendor) continue;
    if (!entries.some((e) => covers(e, f))) out.fail.push(`${f}: bundled data with no entry (licence and source) in scripts/licences.json`);
  }
  for (const [i, l] of (sdk?.files ?? []).entries()) {
    for (const k of ['vendor', 'sdk_version', 'file', 'source', 'sha256', 'licence']) {
      if (!l[k]) out.fail.push(`vendor/sdk-manifest.json: file #${i} (${l.file ?? '?'}) has no ${k}`);
    }
  }
  if (!sdk?.files?.length) out.fail.push('vendor/sdk-manifest.json: lists no files');
}

function run(policy) {
  const out = { fail: [], warn: [] };
  const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked'], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28 }));
  checkRust(meta, policy, out);
  checkNpm(JSON.parse(readFileSync(join(root, 'web/package-lock.json'), 'utf8')), policy, out);
  const files = execFileSync('git', ['ls-files'], { cwd: root, encoding: 'utf8' }).split('\n').filter(Boolean);
  checkData(files, policy, JSON.parse(readFileSync(join(root, 'vendor/sdk-manifest.json'), 'utf8')), (p) => existsSync(join(root, p)), out);
  return { out, n: meta.packages.length };
}

function selfTest() {
  const policy = JSON.parse(readFileSync(join(root, 'scripts/licences.json'), 'utf8'));
  let bad = 0;
  const expect = (name, cond) => { if (!cond) { console.error(`self-test FAILED: ${name}`); bad++; } };
  const exprs = [
    ['MIT', true], ['MIT OR Apache-2.0', true], ['MIT/Apache-2.0', true], ['Apache-2.0 WITH LLVM-exception OR MIT', true],
    ['(MIT OR Apache-2.0) AND Unicode-3.0', true], ['MIT OR GPL-3.0-only', true],
    ['GPL-3.0-only', false], ['MIT AND GPL-3.0-only', false], ['AGPL-3.0-or-later', false], ['LGPL-2.1-or-later OR GPL-2.0', false],
    ['Apache-2.0 WITH Some-Other-exception', false], ['SEE LICENSE IN LICENSE', 'throws'], ['(MIT OR', 'throws'], ['MIT MIT', 'throws']
  ];
  for (const [e, want] of exprs) {
    let got; try { got = allowed(e, policy); } catch { got = 'throws'; }
    expect(`allowed(${e}) = ${want}`, got === want);
  }
  const run1 = (f) => { const out = { fail: [], warn: [] }; f(out); return out; };
  const pol = { ...policy, exceptions: { rust: [{ name: 'weird', licence: 'JSON', reason: 'x', status: 'needs-owner-decision' }, { name: 'noreason', licence: 'JSON' }], npm: [] } };
  let o = run1((x) => checkRust({ packages: [{ name: 'a', version: '1', license: 'GPL-3.0-only' }] }, pol, x));
  expect('a GPL crate fails', o.fail.length === 1);
  o = run1((x) => checkRust({ packages: [{ name: 'a', version: '1' }] }, pol, x));
  expect('a crate without a licence fails', o.fail.length === 1);
  o = run1((x) => checkRust({ packages: [{ name: 'weird', version: '1', license: 'JSON' }] }, pol, x));
  expect('an exception passes and warns', o.fail.length === 0 && o.warn.length === 1);
  o = run1((x) => checkRust({ packages: [{ name: 'weird', version: '2', license: 'JSON AND GPL-3.0-only' }] }, pol, x));
  expect('an exception does not cover a changed licence', o.fail.length === 1);
  o = run1((x) => checkRust({ packages: [{ name: 'noreason', version: '2', license: 'JSON' }] }, pol, x));
  expect('an exception needs a reason', o.fail.length === 1);
  o = run1((x) => checkNpm({ packages: { '': {}, 'node_modules/x': { version: '1' }, 'node_modules/d': { version: '1', dev: true }, 'node_modules/y': { version: '1', license: 'MIT' } } }, pol, x));
  expect('an npm package without a licence fails, a dev one and a good one do not', o.fail.length === 1);
  const sdk = { files: [{ vendor: 'V', sdk_version: '1', file: 'f', source: 's', sha256: 'h', licence: 'l' }] };
  const dpol = { data: [{ path: 'vendor/ok', licence: 'l', source: 's' }, { path: 'vendor/gone', licence: 'l', source: 's' }, { path: 'vendor/nolic', source: 's' }] };
  o = run1((x) => checkData(['vendor/ok/a.h', 'vendor/other/b.h', 'crates/c/data/new.json', 'crates/c/data/README.md', 'crates/c/src/x.rs'], dpol, sdk, (p) => p !== 'vendor/gone', x));
  expect('an unlisted vendor file and data file fail, a README and source do not, a dangling entry and an entry without licence fail', o.fail.length === 4);
  o = run1((x) => checkData(['vendor/ok/a.h'], dpol, { files: [{ vendor: 'V', file: 'f' }] }, () => true, x));
  expect('an SDK library without version, source, sha256 and licence fails', o.fail.filter((m) => m.includes('sdk-manifest')).length === 4);
  if (bad) process.exit(1);
  console.log('licence check self-test ok');
}

if (process.argv.includes('--self-test')) selfTest();
else if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const policy = JSON.parse(readFileSync(join(root, 'scripts/licences.json'), 'utf8'));
  const { out, n } = run(policy);
  for (const w of out.warn) console.warn(`WARNING ${w}`);
  for (const f of out.fail) console.error(`FAIL ${f}`);
  if (out.fail.length) { console.error(`${out.fail.length} licence problem(s)`); process.exit(1); }
  console.log(`licence checks ok (${n} Rust packages, npm production packages, bundled data)`);
}
