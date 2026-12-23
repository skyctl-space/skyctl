// Captures the app's own screen for the site, in WebKit, from the simulators. Not part of the build.
// 1. Start a server with its own folders (never the project's):  skyctl-server --bind 127.0.0.1:18277 --data-dir <tmp>/data --config-file <tmp>/c.json --web-dir <a built web/dist>
// 2. node tools/capture-app.mjs <out> setup 390x800 Track day      (sets up the Sun profile, the simulated camera and mount, tracks, calibrates, holds, then captures)
//    node tools/capture-app.mjs <out> x 390x800 Record day          (captures only)   ·   1240x800 for the wide screen
// The Sun larger than the frame: PUT /api/camera/roi {x:520,y:40,width:640,height:480}, then POST /api/tracking/start {mode:'limb',radius:300}, calibrate, hold.
// The Prominence view (section-prominence-view.png), on a FRESH server (it sets a throw-away password on it), dark theme, the picture with its
// rail, cards and strip, nothing clipped:
//    node tools/capture-app.mjs src/img-src/section-prominence-view prominence
// CAPTURE_BASE names another server address. It needs the simulator's eclipse view (sim_eclipse): that is what draws prominences.
// Copy the PNGs to src/img-src/ (app-track-phone.png, app-record-phone.png, app-track-desktop.png) and run ./build.sh --images.
// WebKit sometimes hangs in newPage: stop it and run again.
import { requireNeutralHost } from '../../../web/e2e/neutral-host.mjs'
import { createRequire } from 'node:module'; import path from 'node:path'; import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url));
const require = createRequire(path.join(process.env.SKYCTL_WEB_DIR || path.join(here, '..', '..', '..', 'web'), 'package.json'));
const { webkit } = require('@playwright/test');
const base = process.env.CAPTURE_BASE || 'http://127.0.0.1:18277', out = process.argv[2];
await requireNeutralHost(base)
const api = (m, p, b) => fetch(base + '/api' + p, { method: m, headers: { 'content-type': 'application/json' }, body: b ? JSON.stringify(b) : undefined }).then((r) => r.text());
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const st = async () => JSON.parse(await api('GET', '/status'));
const step = process.argv[3];
if (step === 'prominence') {
  await api('PUT', '/ui', { key: 'ui.tour_seen', value: true }); // no welcome dialog over the picture
  // the Guiding card top left and the mask slider top right, so nothing covers the edge and its prominences
  await api('PUT', '/ui', { key: 'hud.layout.wide', value: { guide: { on: true, fx: 0, fy: 0, min: false }, mask: { on: true, fx: 1, fy: 0, min: false } } });
  await api('PUT', '/profile', { id: 'sun_ha' });
  await api('POST', '/camera/open', { driver: 'simulator', id: 'sim0' });
  await api('POST', '/mount/connect', { driver: 'simulator' });
  await api('PUT', '/site', { latitude: 40.0, longitude: -105.0 });
  await api('POST', '/mount/tracking', { enabled: true });
  // the Sun larger than the frame; the eclipse view with the Moon not yet on it, only for its prominences
  console.log(await api('PUT', '/camera/roi', { x: 160, y: 44, width: 640, height: 480 }));
  for (const [id, value] of [['sim_eclipse', 0.001], ['sim_eclipse_miss', 1], ['exposure_us', 9000]]) console.log(id, await api('PUT', '/camera/control', { id, value }));
  await api('PUT', '/preview', { stretch: true });
  await wait(2500);
  console.log('track', (await api('POST', '/tracking/start', { mode: 'limb', radius: 300 })).slice(0, 160));
  await wait(2000);
  console.log('cal', (await api('POST', '/guiding/calibrate')).slice(0, 160));
  for (let i = 0; i < 90; i++) { await wait(1000); const s = await st(); if (s.guiding.calibration && s.guiding.state !== 'calibrating') break; }
  console.log('guide', (await api('POST', '/guiding/start', {})).slice(0, 160));
  await api('PUT', '/coronagraph', { enabled: true, scale: 1.0 });
  await wait(30000);
  console.log('record', (await api('POST', '/capture/sequence', { seconds: 600 })).slice(0, 160));
  const b = await webkit.launch();
  const c = await b.newContext({ viewport: { width: 1180, height: 820 }, deviceScaleFactor: 2, colorScheme: 'dark' });
  const p = await c.newPage(); p.setDefaultTimeout(8000);
  await p.goto(base, { waitUntil: 'commit' }); await p.waitForTimeout(3000);
  // a throw-away password, so the "No password" chip is not in the picture (the browser is signed in by setting it)
  await c.request.put(base + '/api/auth/password', { data: { new: 'practice-sky-capture' }, headers: { origin: base } });
  await p.reload({ waitUntil: 'commit' }); await p.waitForTimeout(3000);
  await p.getByRole('button', { name: 'Not now' }).or(p.getByRole('link', { name: 'Not now' })).first().click().catch(() => console.log('no setup wizard to close'));
  await p.waitForTimeout(40000); // the guider's averaged error settles
  // the controls folded away (a larger picture); the clipping chip of the few hot pixels of the limb closed
  await p.getByRole('button', { name: 'Hide controls' }).click();
  await p.getByRole('button', { name: /^(Dismiss|Discard|Close)/ }).first().click({ timeout: 2000 }).catch(() => {});
  await p.waitForTimeout(3000);
  // the rail (with the lit Prominence button), the picture with its cards, and the strip under it (the running recording's buffer): nothing cut
  const clip = await p.evaluate(() => { const r = document.querySelector('.vitals').getBoundingClientRect(); return { x: 0, y: 0, width: r.right, height: r.bottom }; });
  await p.screenshot({ path: `${out}.png`, clip });
  await b.close();
  process.exit(0);
}
if (step === 'setup') {
  console.log(await api('PUT', '/profile', { id: 'sun_ha' }));
  console.log((await api('POST', '/camera/open', { driver: 'simulator', id: 'sim0' })).slice(0, 120));
  console.log((await api('POST', '/mount/connect', { driver: 'simulator' })).slice(0, 120));
  await api('PUT', '/site', { latitude: 40.0, longitude: -105.0 });
  await api('POST', '/mount/tracking', { enabled: true });
  await api('PUT', '/preview', { stretch: true });
  await wait(2500);
  console.log('track', (await api('POST', '/tracking/start', { mode: 'sun_disc' })).slice(0, 160));
  await wait(2000);
  console.log('cal', (await api('POST', '/guiding/calibrate')).slice(0, 160));
  for (let i = 0; i < 60; i++) { await wait(1000); const s = await st(); if (s.guiding.calibration && s.guiding.state !== 'calibrating') break; }
  console.log('guide', (await api('POST', '/guiding/start', {})).slice(0, 160));
  await wait(8000);
}
const s = await st(); console.log(s.guiding.state, s.guiding.error_px, JSON.stringify(s.tracking).slice(0, 200), s.error, JSON.stringify(s.roi), JSON.stringify(s.notices).slice(0, 300));
if (step === 'status') process.exit(0);
const [w, h] = (process.argv[4] || '390x800').split('x').map(Number);
const tab = process.argv[5] || 'Track';
const b = await webkit.launch();
const c = await b.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: 2, isMobile: w < 600, hasTouch: w < 600 });
const p = await c.newPage(); p.setDefaultTimeout(8000); console.error("page");
await p.goto(base, { waitUntil: "commit" }); console.error("goto"); await p.waitForTimeout(2000);
await p.getByText('Not now').click({ timeout: 1500 }).catch(() => {});
await p.getByRole('button', { name: 'Dismiss' }).click({ timeout: 1500 }).catch(() => {});
if (process.argv[6] === 'day') await p.getByRole('button', { name: /daylight theme/ }).click({ timeout: 2000 }).catch(() => {});
await p.getByRole('tab', { name: new RegExp('^' + tab) }).click(); await p.waitForTimeout(2500);
for (const name of (process.argv[7] || '').split(',').filter(Boolean)) { await p.getByRole('button', { name: new RegExp(name) }).first().click({ timeout: 3000 }).catch((e) => console.log('no', name)); await p.waitForTimeout(1500); }
console.error("shot"); await p.screenshot({ path: `${out}.png` });
console.log(await p.evaluate(() => [...document.querySelectorAll('button,[role=tab]')].map((e) => (e.getAttribute('aria-label') || e.textContent || '').trim().slice(0, 30)).join(' | ')));
await b.close();
