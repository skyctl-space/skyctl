import { defineConfig, devices } from '@playwright/test'

// Runs against the real server binary with the simulated camera and mount (never touches hardware).
//   npm run build && cargo build --release -p skyctl-server && npx playwright test
// Against a real Pi instead (read-only checks only):  E2E_URL=http://astropi.local:8080 npx playwright test --grep @pi
const external = process.env.E2E_URL
// a free port when several test runs share a machine:  E2E_PORT=18123 npx playwright test
const port = process.env.E2E_PORT ?? '18101'
// the security tests set a password, which every later test would have to sign in to: they run on servers of their own (one per project, so the second
// project does not meet the first one's password), started with no password and left behind when the run ends
const securedPorts = { phone: Number(port) + 1, desktop: Number(port) + 2 }
const serverCommand = (p: number, dir: string, reminder = true) => `rm -rf ${dir} && ${reminder ? '' : 'SKYCTL_TEST_NO_REMINDER=1 '}SKYCTL_TEST_ROUTES=1 SKYCTL_POWER_OFF_DRY_RUN=1 SKYCTL_POWER_OFF_COUNTDOWN_S=4 "${process.env.SKYCTL_BIN ?? '../target/release/skyctl-server'}" --bind 127.0.0.1:${p} --web-dir dist --data-dir ${dir}/data --config-file ${dir}/cfg.json`
export default defineConfig({
  testDir: './e2e',
  globalSetup: './e2e/global-setup.ts',
  timeout: 30_000,
  workers: 1,
  // CI retries a failed test once; the list reporter then calls it flaky, and the JSON report is read by scripts/flaky-summary.mjs, which puts every test that
  // needed a retry in the job summary: a flake is reported, not hidden (see docs/project/development.md, "Flaky tests: the rules")
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['list'], ['json', { outputFile: 'test-results/report.json' }]] : [['list']],
  use: { baseURL: external ?? `http://127.0.0.1:${port}`, trace: 'retain-on-failure',
    // the tests match English text: the browser says it speaks English (the page's language setting then follows it), whatever the machine's own language is
    locale: 'en-US' },
  projects: [
    { name: 'phone', use: { ...devices['Pixel 7'] }, testIgnore: /security\.spec/ },
    { name: 'desktop', use: { viewport: { width: 1280, height: 800 } }, testIgnore: /security\.spec/ },
    { name: 'secured-phone', use: { ...devices['Pixel 7'], baseURL: `http://127.0.0.1:${securedPorts.phone}` }, testMatch: /security\.spec/ },
    { name: 'secured-desktop', use: { viewport: { width: 1280, height: 800 }, baseURL: `http://127.0.0.1:${securedPorts.desktop}` }, testMatch: /security\.spec/ },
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
    ...[['.e2e-secured-phone', securedPorts.phone], ['.e2e-secured-desktop', securedPorts.desktop]].map(([dir, p]) => ({
      command: serverCommand(p as number, dir as string),
      url: `http://127.0.0.1:${p}/api/status`,
      reuseExistingServer: false,
      timeout: 20_000,
    })),
  ],
})
