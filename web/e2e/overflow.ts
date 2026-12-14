import type { Page } from '@playwright/test'

/** Every element whose bottom (or right edge) is outside the window, with the nearest ancestor that clips it.
 *  Used by fixed-view.spec.ts, and by hand to find what makes the document taller than the window:
 *  `console.log(await overflowing(page))`. An element inside a scrolling panel is reported with `clippedBy`, so the
 *  real offenders (nothing clips them) are the ones with `clippedBy: null`. */
export type Overflow = { el: string; bottom: number; right: number; clippedBy: string | null }

export const overflowing = (page: Page): Promise<Overflow[]> => page.evaluate(() => {
  const name = (e: Element) => `${e.tagName.toLowerCase()}${e.id ? '#' + e.id : ''}${typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\s+/).join('.') : ''}`
  const out: { el: string; bottom: number; right: number; clippedBy: string | null }[] = []
  for (const e of Array.from(document.querySelectorAll('*'))) {
    const r = e.getBoundingClientRect()
    if (r.width === 0 && r.height === 0) continue
    if (r.bottom <= window.innerHeight + 0.5 && r.right <= window.innerWidth + 0.5) continue
    let clip: Element | null = null
    for (let p = e.parentElement; p; p = p.parentElement) {
      const cs = getComputedStyle(p)
      if (cs.position === 'fixed') break
      if (p !== document.documentElement && p !== document.body && /(hidden|clip|auto|scroll)/.test(cs.overflowY + cs.overflowX)) { clip = p; break }
    }
    out.push({ el: name(e), bottom: Math.round(r.bottom), right: Math.round(r.right), clippedBy: clip ? name(clip) : null })
  }
  return out
})

/** The document's own size against the window's, and where it is scrolled to. */
export const documentSize = (page: Page) => page.evaluate(() => ({
  scrollHeight: document.documentElement.scrollHeight, innerHeight: window.innerHeight,
  scrollWidth: document.documentElement.scrollWidth, innerWidth: window.innerWidth,
  bodyScrollHeight: document.body.scrollHeight, scrollY: window.scrollY, scrollX: window.scrollX,
}))
