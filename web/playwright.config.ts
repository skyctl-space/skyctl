import { defineConfig, devices } from '@playwright/test'

// Runs against the real server binary with the simulated camera and mount (never touches hardware).
//   npm run build && cargo build --release -p rustflare-server && npx playwright test
// Against a real Pi instead (read-only checks only):  E2E_URL=http://astropi.local:8080 npx playwright test --grep @pi
const external = process.env.E2E_URL
// a free port when several test runs share a machine:  E2E_PORT=18123 npx playwright test
const port = process.env.E2E_PORT ?? '18101'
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
    { name: 'phone', use: { ...devices['Pixel 7'] } },
    { name: 'desktop', use: { viewport: { width: 1280, height: 800 } } },
  ],
  webServer: external ? undefined : {
    // the power-off is announced and not done, after a countdown of 4 s (the real one is 60 s)
    // the simulator-only routes (/api/debug/sim-*) are off in production and on here (RUSTFLARE_TEST_ROUTES, ADR 0057)
    command: `rm -rf .e2e-data && RUSTFLARE_TEST_ROUTES=1 RUSTFLARE_POWER_OFF_DRY_RUN=1 RUSTFLARE_POWER_OFF_COUNTDOWN_S=4 "${process.env.RUSTFLARE_BIN ?? '../target/release/rustflare-server'}" --bind 127.0.0.1:${port} --web-dir dist --data-dir .e2e-data/data --config-file .e2e-data/cfg.json`,
    url: `http://127.0.0.1:${port}/api/status`,
    reuseExistingServer: false,
    timeout: 20_000,
  },
})
