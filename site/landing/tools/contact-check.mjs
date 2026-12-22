// The contact form: builds the site twice (no key, then a test key), then checks the empty state, a mocked success, a mocked failure,
// the honeypot and the no-JS markup. Screenshots (optional): SHOTS=<folder>. Needs WebKit like check.mjs (SKYCTL_WEB_DIR points at a web/ with @playwright/test).
import { createRequire } from 'node:module'; import fs from 'node:fs'; import path from 'node:path'; import os from 'node:os';
import { execFileSync } from 'node:child_process'; import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url)); const root = path.join(here, '..');
const require = createRequire(path.join(process.env.SKYCTL_WEB_DIR || path.join(root, '..', '..', 'web'), 'package.json'));
const { webkit } = require('@playwright/test');
const { serve } = await import('./serve.mjs');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'contact-'));
const build = (out, key) => execFileSync('node', [path.join(root, 'src/build.mjs')], { env: { ...process.env, SITE_OUT: out, SITE_CONTACT_ACCESS_KEY: key }, stdio: 'pipe' });
const off = path.join(tmp, 'off'), on = path.join(tmp, 'on');
build(off, ''); build(on, 'test-key-0000');
let bad = 0; const ok = (c, m) => { console.log((c ? 'ok   ' : 'FAIL ') + m); if (!c) bad++; };
const browser = await webkit.launch();
const shots = process.env.SHOTS; if (shots) fs.mkdirSync(shots, { recursive: true });
const snap = async (page, n) => { if (shots) await page.screenshot({ path: path.join(shots, n + '.png'), fullPage: true }); };

// 1. the empty key: a calm note, no form, no CSP that names a service, no key anywhere
{
  const a = await serve(off); const page = await browser.newPage({ viewport: { width: 390, height: 844 } });
  await page.goto(`http://127.0.0.1:${a.port}/contact/`);
  ok(await page.locator('#contact-form').count() === 0, 'empty key: no form');
  ok(/not switched on yet/.test(await page.locator('.cnote').innerText()), 'empty key: the calm note is shown');
  ok(await page.locator('.cnote a[href*="/issues/new/choose"]').count() === 1, 'empty key: the note links the issue chooser');
  await snap(page, 'contact-empty-390'); await page.close(); a.srv.close();
}
// 2. a key: success, failure, honeypot
const a = await serve(on);
for (const [w, h] of [[390, 844], [1440, 900]]) {
  const ctx = await browser.newContext({ viewport: { width: w, height: h } }); const page = await ctx.newPage();
  const posts = []; let mode = 'ok';
  const external = [];
  page.on('request', (r) => { if (!r.url().startsWith(`http://127.0.0.1:${a.port}`)) external.push(r.url()); });
  await page.route('https://api.web3forms.com/submit', async (route) => {
    const req = route.request(); const pd = req.postData() || '';
    const ct = req.headers()['content-type'] || '';
    const fields = {}; if (/multipart\/form-data/.test(ct)) for (const m of pd.matchAll(/name="([^"]+)"\r\n\r\n([\s\S]*?)\r\n--/g)) fields[m[1]] = m[2];
    if (req.method() === 'POST') posts.push({ ...fields, _multipart: /multipart\/form-data/.test(ct) });
    const cors = { 'access-control-allow-origin': '*', 'access-control-allow-headers': '*' };
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: cors });
    if (mode === 'ok') return route.fulfill({ status: 200, headers: cors, contentType: 'application/json', body: '{"success":true}' });
    if (mode === 'bad') return route.fulfill({ status: 400, headers: cors, contentType: 'application/json', body: '{"success":false,"message":"nope"}' });
    return route.abort();
  });
  await page.goto(`http://127.0.0.1:${a.port}/contact/`);
  const f = page.locator('#contact-form');
  ok(await f.getAttribute('action') === 'https://api.web3forms.com/submit' && await f.getAttribute('method') === 'post', `${w}: no-JS fallback is a normal POST to the service`);
  ok(await f.locator('input[name=access_key]').getAttribute('value') === 'test-key-0000', `${w}: the access key is a hidden field`);
  ok(await page.locator('#contact-status[role=status][aria-live=polite]').count() === 1, `${w}: status region is aria-live`);
  ok(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth), `${w}: no horizontal scroll`);
  const labels = await page.evaluate(() => [...document.querySelectorAll('#contact-form input:not([type=hidden]):not([type=checkbox]),select,textarea')].every((e) => document.querySelector(`label[for="${e.id}"]`)));
  ok(labels, `${w}: every field has a label`);
  await snap(page, `contact-form-${w}`);
  // required message
  await page.click('button[type=submit]'); ok(posts.length === 0, `${w}: an empty message is not sent`);
  // success
  await page.fill('#c-name', 'Ada'); await page.fill('#c-email', 'ada@example.test'); await page.selectOption('#c-topic', 'press'); await page.fill('#c-msg', 'Hello there');
  await page.click('button[type=submit]'); await page.locator('#contact-status.ok').waitFor();
  ok(posts.length === 1 && posts[0].message === 'Hello there' && posts[0].email === 'ada@example.test' && posts[0].access_key === 'test-key-0000' && posts[0]._multipart && /Press/.test(posts[0].subject), `${w}: success posts the fields as multipart FormData`);
  ok(/was sent/.test(await page.locator('#contact-status').innerText()) && await page.inputValue('#c-msg') === '', `${w}: success is said in the page and the form is cleared`);
  await snap(page, `contact-success-${w}`);
  // failure
  mode = 'bad'; await page.fill('#c-msg', 'Try again'); await page.click('button[type=submit]'); await page.locator('#contact-status.err').waitFor();
  ok(/not sent: nope/.test(await page.locator('#contact-status').innerText()) && await page.inputValue('#c-msg') === 'Try again', `${w}: an error keeps the text and says so`);
  mode = 'down'; await page.click('button[type=submit]'); await page.locator('#contact-status.err').waitFor(); ok(await page.locator('button[type=submit]').isEnabled(), `${w}: a lost connection re-enables the button`);
  await snap(page, `contact-error-${w}`);
  // honeypot: no request
  const n = posts.length; await page.evaluate(() => { document.getElementById('c-hp').checked = true; }); mode = 'ok';
  await page.click('button[type=submit]'); await page.waitForTimeout(300); ok(posts.length === n, `${w}: a filled honeypot sends nothing`);
  const other = external.filter((u) => u !== 'https://api.web3forms.com/submit');
  ok(other.length === 0, `${w}: nothing but the form service was requested (${other.join(' ') || 'none'})`);
  await ctx.close();
}
const html = fs.readFileSync(path.join(on, 'contact/index.html'), 'utf8');
ok(/Content-Security-Policy/.test(html) && /connect-src 'self' https:\/\/api\.web3forms\.com;/.test(html) && !/\*/.test(html.match(/Content-Security-Policy" content="([^"]*)"/)[1]), 'CSP names the service host, no wildcard');
ok(!/[\w.+-]+@[\w-]+\.[a-z]{2,}|mailto:/i.test(html), 'no email address in the page');
ok(fs.readFileSync(path.join(on, 'sitemap.xml'), 'utf8').includes('/contact/') && !fs.readFileSync(path.join(on, 'sitemap.xml'), 'utf8').includes('/contact/sent/'), 'sitemap has /contact/, not /contact/sent/');
a.srv.close(); await browser.close(); fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `${bad} problems` : 'contact: all checks passed'); process.exit(bad ? 1 : 0);
