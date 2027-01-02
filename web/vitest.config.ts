import { defineConfig } from 'vitest/config'

// The pure logic of the page, without a browser or a server: `npm run test:unit` (seconds). Tests live in web/unit/*.test.ts and import from ../src.
// Anything that needs a page or the API stays a Playwright spec in web/e2e (docs/project/testing.md).
export default defineConfig({ test: { include: ['unit/**/*.test.ts'], environment: 'node' } })
