// The return address rule of the location hop (ADR 0062, 4), tested on the very text of site/location/index.html (kept out of site/ so the Pages upload never carries it).
// Run: node --test scripts/test-location-hop.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const html = readFileSync(fileURLToPath(new URL('../site/location/index.html', import.meta.url)), 'utf8');
const rule = /\/\/ RULE-BEGIN\n([\s\S]*?)\/\/ RULE-END/.exec(html)?.[1];
assert.ok(rule, 'the rule is between RULE-BEGIN and RULE-END');
const returnUrlOk = new Function(`${rule}; return returnUrlOk;`)();

test('private and local addresses are accepted', () => {
  for (const ok of [
    'http://garden-scope.local/',
    'http://garden-scope.local:8080/',
    'http://192.168.1.50/',
    'http://192.168.1.50:8080/',
    'http://10.0.0.7/',
    'http://172.16.0.1/',
    'http://172.31.255.254/',
    'http://169.254.3.4/',
    'http://100.64.0.9/',
    'http://100.127.1.1/',
    'http://localhost:8080/',
    'http://127.0.0.1:8080/',
    'http://[fe80::1]/',
    'http://[fd12:3456::1]:8080/',
    'http://[::1]/',
  ]) assert.equal(returnUrlOk(ok), ok, ok);
});

test('hostile or public addresses are refused', () => {
  for (const bad of [
    'http://192.168.1.50@evil.example/',
    'http://evil.example@192.168.1.50/',
    'http://user:pw@box.local/',
    'http://evil.example/.local',
    'http://evil.example/',
    'http://box.local.evil.example/',
    'http://evil.local.example/',
    'https://box.local/',
    'javascript:alert(1)',
    'data:text/html,hi',
    'file:///etc/passwd',
    '//box.local/',
    'box.local',
    'http://box.local',
    'http://box.local/x',
    'http://box.local/?q=1',
    'http://box.local/#x',
    'http://box.local\\@evil.example/',
    'http://8.8.8.8/',
    'http://172.32.0.1/',
    'http://172.15.0.1/',
    'http://100.128.0.1/',
    'http://192.169.1.1/',
    'http://169.253.1.1/',
    'http://[2001:db8::1]/',
    'http://[fec0::1]/',
    'http://.local/',
    'http://-a.local/',
    'http://a..local/',
    'http://box.local:0/',
    'http://box.local:99999/',
    'http://0xc0a80132/',
    'http://3232235826/',
    'http://192.168.1.50.evil.example/',
    'HTTP://BOX.LOCAL/',
    'http://box.local:80/',
    ' http://box.local/',
    '',
    undefined,
    null,
  ]) assert.equal(returnUrlOk(bad), null, String(bad));
});

test('the page keeps nothing and sends nothing', () => {
  const code = html.replace(/<!--[\s\S]*?-->/g, '');
  for (const word of ['localStorage', 'sessionStorage', 'indexedDB', 'document.cookie', 'XMLHttpRequest', 'fetch(', 'sendBeacon', 'WebSocket', '<script src', '<img', '<link', '<iframe', '<form']) {
    assert.ok(!code.includes(word), `the page must not use ${word}`);
  }
});
