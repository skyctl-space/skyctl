import { readFileSync } from 'node:fs'

// the version the build serves the component under: the pin in vendor/skyview-manifest.json, `0.0.0` while it holds placeholders (as web/vite.config.ts decides it)
const manifest = JSON.parse(readFileSync(new URL('../../vendor/skyview-manifest.json', import.meta.url), 'utf8')) as { released: boolean; version: string }
export const SKYVIEW_VERSION = manifest.released ? manifest.version : '0.0.0'
