import { Page, test } from '@playwright/test'
import fs from 'node:fs'
import path from 'node:path'

/**
 * The pinned skyview artifact for the browser tests. The box serves it at `/sky/skyview/...` and `/sky/pack/...` (milestone I5); a test that draws the map
 * needs the real files, which are NOT in the repository: `SKYVIEW_E2E_DIR` is a folder with `v/` (sky-view.js, the wasm glue, the wasm and the font) and
 * `pk/` (the pack). Where it is not set the map specs skip and say why, and the specs that do not draw the map (the failure state) still run.
 */
export const ARTIFACT_DIR = process.env.SKYVIEW_E2E_DIR && fs.existsSync(path.join(process.env.SKYVIEW_E2E_DIR, 'v', 'sky-view.js')) ? process.env.SKYVIEW_E2E_DIR : null
export const needArtifact = () => test.skip(!ARTIFACT_DIR, 'SKYVIEW_E2E_DIR (a built skyview artifact) is not set')
const TYPES: Record<string, string> = { '.js': 'text/javascript', '.wasm': 'application/wasm', '.ttf': 'font/ttf', '.json': 'application/json', '.txt': 'text/plain' }

export async function serveArtifact(page: Page) {
  const dir = ARTIFACT_DIR!
  await page.route('**/sky/skyview/artifact.json', (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify({ version: '0.0.0-test', pack: { pack_version: '2026.12.1' } }) }))
  const file = (root: string) => async (r: import('@playwright/test').Route) => {
    const rel = decodeURIComponent(new URL(r.request().url()).pathname.split('/').slice(4).join('/'))
    const p = path.join(dir, root, rel)
    if (rel.includes('..') || !fs.existsSync(p)) return r.fulfill({ status: 404, body: '' })
    return r.fulfill({ contentType: TYPES[path.extname(p)] ?? 'application/octet-stream', body: fs.readFileSync(p), headers: { 'cache-control': 'no-store' } })
  }
  await page.route('**/sky/skyview/0.0.0-test/**', file('v'))
  await page.route('**/sky/pack/2026.12.1/**', file('pk'))
}
