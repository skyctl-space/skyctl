import { SKYVIEW_VERSION } from './e2e/skyview-version'
import { defineConfig, devices } from '@playwright/test'
import { SIZE_KEY } from './e2e/gloves'

// Runs against the real server binary with the simulated camera and mount (never touches hardware).
//   npm run build && cargo build --release -p skyctl-server && npx playwright test
// Against a real Pi instead (read-only checks only):  E2E_URL=http://astropi.local:8080 npx playwright test --grep @pi
const external = process.env.E2E_URL
// screenshots are committed to a public repository: every server started here calls its computer `skybox`, never this machine's real name
process.env.SKYCTL_HOSTNAME = 'skybox'
// a free port when several test runs share a machine:  E2E_PORT=18123 npx playwright test
const port = process.env.E2E_PORT ?? '18101'
// the security tests set a password, which every later test would have to sign in to: they run on servers of their own (one per project, so the second
// project does not meet the first one's password), started with no password and left behind when the run ends
const securedPorts = { phone: Number(port) + 1, desktop: Number(port) + 2 }
// the Remote access tests (remote.spec.ts) have servers of their own too: a password, and a stand-in `tailscale` first on the PATH (web/e2e/fixtures/fake-tailscale/)
const remotePorts = { phone: Number(port) + 3, desktop: Number(port) + 4 }
const remoteCommand = (p: number, dir: string) => `rm -rf ${dir} && mkdir -p ${dir}/ts/bin && FAKE_TS_STATE="$PWD/${dir}/ts" PATH="$PWD/${dir}/ts/bin:$PWD/e2e/fixtures/fake-tailscale/bin:$PATH" SKYCTL_REMOTE_BIND=off SKYCTL_ALLOWED_HOSTS=plain.skyctl.test SKYCTL_TEST_NO_REMINDER=1 SKYCTL_TEST_ROUTES=1 "${process.env.SKYCTL_BIN ?? '../target/release/skyctl-server'}" --bind 127.0.0.1:${p} --web-dir dist --data-dir ${dir}/data --config-file ${dir}/cfg.json`
// the box serves the stand-in skyview component under the pinned version, as the package would
// the Deep sky mode (deepsky.spec.ts) has a server of its own: its specs switch the box's mode and set the warm-up timings
const deepSkyPort = Number(port) + 5
// the Wi-Fi tests (wifi.spec.ts) have servers of their own: the Wi-Fi simulator (SKYCTL_WIFI_SIM=1, in memory, changes nothing on the machine) keeps state between calls
const wifiPorts = { phone: Number(port) + 6, desktop: Number(port) + 7 }
// the 12 V outputs tests (poweroutputs.spec.ts) have servers of their own: a simulated box with four ports (SKYCTL_POWER_SIM=1), which no other test server has
const outputPorts = { phone: Number(port) + 11, desktop: Number(port) + 12 }
const outputCommand = (p: number, dir: string) => `rm -rf ${dir} && mkdir -p ${dir} && SKYCTL_POWER_SIM=1 SKYCTL_REMOTE_BIND=off SKYCTL_TEST_NO_REMINDER=1 SKYCTL_TEST_ROUTES=1 "${process.env.SKYCTL_BIN ?? '../target/release/skyctl-server'}" --bind 127.0.0.1:${p} --web-dir dist --data-dir ${dir}/data --config-file ${dir}/cfg.json`
// the Computer tests (computer.spec.ts) have servers of their own: a simulated ASIAIR or Raspberry Pi (SKYCTL_COMPUTER_SIM), four simulated 12 V ports and the Wi-Fi simulator
const computerPorts = { phone: Number(port) + 13, desktop: Number(port) + 14 }
const computerCommand = (p: number, dir: string) => `rm -rf ${dir} && mkdir -p ${dir} && SKYCTL_COMPUTER_SIM=1 SKYCTL_POWER_SIM=1 SKYCTL_WIFI_SIM=1 SKYCTL_REMOTE_BIND=off SKYCTL_TEST_NO_REMINDER=1 SKYCTL_TEST_ROUTES=1 SKYCTL_WARMUP_STEP_MS=400 SKYCTL_WARMUP_HOLD_MS=2000 SKYCTL_WARMUP_READ_MS=200 "${process.env.SKYCTL_BIN ?? '../target/release/skyctl-server'}" --bind 127.0.0.1:${p} --web-dir dist --data-dir ${dir}/data --config-file ${dir}/cfg.json`
// the fleet tests (fleet.spec.ts) have three servers of their own, all with the fleet on: the home box, one it manages and one it only watches
const fleetPorts = [Number(port) + 8, Number(port) + 9, Number(port) + 10]
const wifiCommand = (p: number, dir: string) => `rm -rf ${dir} && mkdir -p ${dir} && SKYCTL_WIFI_SIM=1 SKYCTL_REMOTE_BIND=off SKYCTL_TEST_NO_REMINDER=1 SKYCTL_TEST_ROUTES=1 "${process.env.SKYCTL_BIN ?? '../target/release/skyctl-server'}" --bind 127.0.0.1:${p} --web-dir dist --data-dir ${dir}/data --config-file ${dir}/cfg.json`
const serverCommand = (p: number, dir: string, reminder = true) => `rm -rf ${dir} && mkdir -p ${dir}/skyview && cp -R e2e/fixtures/skyview/stand-in ${dir}/skyview/${SKYVIEW_VERSION} && ${reminder ? '' : 'SKYCTL_TEST_NO_REMINDER=1 '}SKYCTL_TEST_NO_STACKER=1 SKYCTL_SKYVIEW_DIR="$PWD/${dir}/skyview" SKYCTL_NOTIFY_SIM=1 SKYCTL_UPDATE_SIM=1 SKYCTL_TEST_ROUTES=1 SKYCTL_POWER_OFF_DRY_RUN=1 SKYCTL_POWER_OFF_COUNTDOWN_S=4 SKYCTL_WARMUP_STEP_MS=400 SKYCTL_WARMUP_HOLD_MS=2000 SKYCTL_WARMUP_READ_MS=200 "${process.env.SKYCTL_BIN ?? '../target/release/skyctl-server'}" --bind 127.0.0.1:${p} --web-dir dist --data-dir ${dir}/data --config-file ${dir}/cfg.json`
// WebKit (Safari on the iPhone and iPad, the Mac app's window): a small set of tests tagged @webkit on an iPhone viewport, only when asked (SKYCTL_WEBKIT=1), by the
// nightly run (docs/project/testing.md). The project is absent otherwise, so a run of every project never starts it.
const webkit = process.env.SKYCTL_WEBKIT === '1'
// a different time zone for the browser and for the servers than the machine's (the nightly run: SKYCTL_TZ=Pacific/Auckland for the servers, SKYCTL_BROWSER_TZ=America/Los_Angeles for the pages)
if (process.env.SKYCTL_TZ) process.env.TZ = process.env.SKYCTL_TZ // the web servers below inherit it
const browserTz = process.env.SKYCTL_BROWSER_TZ
// the solar suite is Gloves, the size the solar screen always had (e2e/gloves.ts): every server of this file has it stored for its origin. The deep-sky projects
// are Automatic: deep sky's Gloves is its 56 px density, which those tests never had
const glovesAll = { cookies: [], origins: Array.from({ length: 40 }, (_, i) => ({ origin: `http://127.0.0.1:${Number(port) + i}`, localStorage: [{ name: SIZE_KEY, value: 'gloves' }] })) }
// A long behavioural flow (five seconds or more; it asserts what happens, not how it is laid out) carries `@one-viewport` in its title and runs on ONE viewport
// per app: the phone for the solar app and the computer page (the phone is the solar app's own viewport), the desktop for deep sky. Layout and fixed-screen
// checks have no tag and run on both. The second project of each pair skips the tagged tests.
const oneViewport = { grepInvert: /@one-viewport/ }
export default defineConfig({
  testDir: './e2e',
  globalSetup: './e2e/global-setup.ts',
  timeout: 30_000,
  workers: 1,
  // CI retries a failed test once; the list reporter then calls it flaky, and the JSON report is read by scripts/flaky-summary.mjs, which puts every test that
  // needed a retry in the job summary: a flake is reported, not hidden (see docs/project/development.md, "Flaky tests: the rules")
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['list'], ['json', { outputFile: 'test-results/report.json' }]] : [['list']],
  use: { baseURL: external ?? `http://127.0.0.1:${port}`, trace: 'retain-on-failure', storageState: glovesAll,
    // the tests match English text: the browser says it speaks English (the page's language setting then follows it), whatever the machine's own language is
    locale: 'en-US', ...(browserTz ? { timezoneId: browserTz } : {}) },
  projects: [
    ...(webkit ? [{ name: 'webkit', use: { ...devices['iPhone 14'] }, grep: /@webkit/, testIgnore: /poweroutputs\.spec|computer\.spec|fleet\.spec|security\.spec|remote\.spec|wifi\.spec|deepsky(-panels-[a-z]+)?\.spec/ }] : []),
    { name: 'phone', use: { ...devices['Pixel 7'] }, testIgnore: /poweroutputs\.spec|computer\.spec|fleet\.spec|security\.spec|remote\.spec|wifi\.spec|deepsky(-panels-[a-z]+)?\.spec/ },
    { name: 'desktop', use: { viewport: { width: 1280, height: 800 } }, testIgnore: /poweroutputs\.spec|computer\.spec|fleet\.spec|security\.spec|remote\.spec|wifi\.spec|deepsky(-panels-[a-z]+)?\.spec/, ...oneViewport },
    { name: 'deepsky-phone', use: { storageState: { cookies: [], origins: [] }, ...devices['Pixel 7'], baseURL: `http://127.0.0.1:${deepSkyPort}` }, testMatch: /deepsky(-panels-[a-z]+)?\.spec/, ...oneViewport },
    { name: 'deepsky-desktop', use: { storageState: { cookies: [], origins: [] }, viewport: { width: 1280, height: 800 }, baseURL: `http://127.0.0.1:${deepSkyPort}` }, testMatch: /deepsky(-panels-[a-z]+)?\.spec/ },
    { name: 'deepsky-fleet', use: { storageState: { cookies: [], origins: [] }, viewport: { width: 1280, height: 800 } }, testMatch: /fleet\.spec/ },
    { name: 'secured-phone', use: { ...devices['Pixel 7'], baseURL: `http://127.0.0.1:${securedPorts.phone}` }, testMatch: /security\.spec/ },
    { name: 'secured-desktop', use: { viewport: { width: 1280, height: 800 }, baseURL: `http://127.0.0.1:${securedPorts.desktop}` }, testMatch: /security\.spec/ , ...oneViewport },
    { name: 'wifi-phone', use: { ...devices['Pixel 7'], baseURL: `http://127.0.0.1:${wifiPorts.phone}` }, testMatch: /wifi\.spec/ },
    { name: 'wifi-desktop', use: { viewport: { width: 1280, height: 800 }, baseURL: `http://127.0.0.1:${wifiPorts.desktop}` }, testMatch: /wifi\.spec/ , ...oneViewport },
    { name: 'outputs-phone', use: { ...devices['Pixel 7'], baseURL: `http://127.0.0.1:${outputPorts.phone}` }, testMatch: /poweroutputs\.spec/ },
    { name: 'outputs-desktop', use: { viewport: { width: 1280, height: 800 }, baseURL: `http://127.0.0.1:${outputPorts.desktop}` }, testMatch: /poweroutputs\.spec/ , ...oneViewport },
    { name: 'computer-phone', use: { ...devices['Pixel 7'], baseURL: `http://127.0.0.1:${computerPorts.phone}` }, testMatch: /computer\.spec/ },
    { name: 'computer-desktop', use: { viewport: { width: 1280, height: 800 }, baseURL: `http://127.0.0.1:${computerPorts.desktop}` }, testMatch: /computer\.spec/ , ...oneViewport },
    { name: 'remote-phone', use: { ...devices['Pixel 7'], baseURL: `http://127.0.0.1:${remotePorts.phone}` }, testMatch: /remote\.spec/ },
    { name: 'remote-desktop', use: { viewport: { width: 1280, height: 800 }, baseURL: `http://127.0.0.1:${remotePorts.desktop}` }, testMatch: /remote\.spec/ , ...oneViewport },
  ],
  webServer: external ? undefined : [
    {
      // the power-off is announced and not done, after a countdown of 4 s (the real one is 60 s)
      // the simulator-only routes (/api/debug/sim-*) are off in production and on here (SKYCTL_TEST_ROUTES, ADR 0057)
      // an open box here reports no reminder: the chip, the gear's dot and the status-bar advice would otherwise show on every screen of every other spec
      command: serverCommand(Number(port), '.e2e-data', false),
      url: `http://127.0.0.1:${port}/api/status`,
      reuseExistingServer: false,
      timeout: 20_000,
    },
    {
      command: `rm -rf .e2e-deepsky && SKYCTL_WARMUP_STEP_MS=400 SKYCTL_WARMUP_HOLD_MS=2000 SKYCTL_WARMUP_READ_MS=200 SKYCTL_TEST_NO_REMINDER=1 SKYCTL_TEST_ROUTES=1 SKYCTL_REMOTE_BIND=off "${process.env.SKYCTL_BIN ?? '../target/release/skyctl-server'}" --bind 127.0.0.1:${deepSkyPort} --web-dir dist --data-dir .e2e-deepsky/data --config-file .e2e-deepsky/cfg.json`,
      url: `http://127.0.0.1:${deepSkyPort}/api/status`,
      reuseExistingServer: false,
      timeout: 20_000,
    },
    ...fleetPorts.map((p, i) => ({
      command: `rm -rf .e2e-fleet-${i} && ${i === 0 ? 'SKYCTL_WIFI_SIM=1 ' : ''}SKYCTL_TEST_NO_REMINDER=1 SKYCTL_TEST_ROUTES=1 SKYCTL_REMOTE_BIND=off "${process.env.SKYCTL_BIN ?? '../target/release/skyctl-server'}" --bind 127.0.0.1:${p} --web-dir dist --data-dir .e2e-fleet-${i}/data --config-file .e2e-fleet-${i}/cfg.json`,
      url: `http://127.0.0.1:${p}/api/hello`,
      reuseExistingServer: false,
      timeout: 20_000,
    })),
    ...[['.e2e-secured-phone', securedPorts.phone], ['.e2e-secured-desktop', securedPorts.desktop]].map(([dir, p]) => ({
      command: serverCommand(p as number, dir as string),
      url: `http://127.0.0.1:${p}/api/status`,
      reuseExistingServer: false,
      timeout: 20_000,
    })),
    ...[['.e2e-wifi-phone', wifiPorts.phone], ['.e2e-wifi-desktop', wifiPorts.desktop]].map(([dir, p]) => ({
      command: wifiCommand(p as number, dir as string),
      url: `http://127.0.0.1:${p}/api/status`,
      reuseExistingServer: false,
      timeout: 20_000,
    })),
    ...[['.e2e-outputs-phone', outputPorts.phone], ['.e2e-outputs-desktop', outputPorts.desktop]].map(([dir, p]) => ({
      command: outputCommand(p as number, dir as string),
      url: `http://127.0.0.1:${p}/api/status`,
      reuseExistingServer: false,
      timeout: 20_000,
    })),
    ...[['.e2e-computer-phone', computerPorts.phone], ['.e2e-computer-desktop', computerPorts.desktop]].map(([dir, p]) => ({
      command: computerCommand(p as number, dir as string),
      url: `http://127.0.0.1:${p}/api/status`,
      reuseExistingServer: false,
      timeout: 20_000,
    })),
    ...[['.e2e-remote-phone', remotePorts.phone], ['.e2e-remote-desktop', remotePorts.desktop]].map(([dir, p]) => ({
      command: remoteCommand(p as number, dir as string),
      url: `http://127.0.0.1:${p}/api/status`,
      reuseExistingServer: false,
      timeout: 20_000,
    })),
  ],
})
