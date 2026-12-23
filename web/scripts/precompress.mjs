#!/usr/bin/env node
// Writes `.br` and `.gz` beside the web files of a folder, at package build time (scripts/build-deb.sh): the box serves them as they are to a browser that takes
// them (crates/server/src/api.rs, skyview.rs) and compresses nothing itself. A file that is small, or does not get smaller, is left as it is.
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { brotliCompressSync, constants, gzipSync } from 'node:zlib'

const KINDS = /\.(js|mjs|css|html|svg|json|wasm|ttf|txt|webmanifest|map)$/
const MIN = 1024
let files = 0, plain = 0, br = 0, gz = 0

function walk(dir) {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, e.name)
    if (e.isDirectory()) walk(path)
    else if (e.isFile() && KINDS.test(e.name) && statSync(path).size >= MIN) {
      const data = readFileSync(path)
      const b = brotliCompressSync(data, { params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_SIZE_HINT]: data.length } })
      const g = gzipSync(data, { level: 9 })
      if (b.length >= data.length || g.length >= data.length) continue
      writeFileSync(`${path}.br`, b)
      writeFileSync(`${path}.gz`, g)
      files++; plain += data.length; br += b.length; gz += g.length
    }
  }
}

const dirs = process.argv.slice(2)
if (!dirs.length) { console.error('usage: precompress.mjs <folder>...'); process.exit(2) }
for (const d of dirs) walk(d)
const kb = (n) => `${Math.round(n / 1024)} KiB`
console.log(`precompressed ${files} files: ${kb(plain)} -> br ${kb(br)}, gzip ${kb(gz)} (the package grows by ${kb(br + gz)})`)
if (!files) process.exit(1)
