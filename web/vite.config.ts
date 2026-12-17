import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import { readFileSync } from 'node:fs'

// skyview's version for More > About: the pin in vendor/skyview-manifest.json, and nothing while it still holds placeholders ("released": false)
const skyview = JSON.parse(readFileSync(new URL('../vendor/skyview-manifest.json', import.meta.url), 'utf8')) as { released: boolean; version: string }

// In dev, run the Rust server on :8080 and `npm run dev` here; requests are proxied.
const target = process.env.SKYCTL_URL ?? 'http://127.0.0.1:8080'
export default defineConfig({
  plugins: [react()],
  define: { __SKYVIEW_VERSION__: JSON.stringify(skyview.released ? skyview.version : '') },
  server: {
    proxy: {
      '/api/ws': { target, ws: true },
      '/api': target,
      '/stream.mjpg': target,
      '/snapshot.jpg': target,
      '/files': target,
    },
  },
})
