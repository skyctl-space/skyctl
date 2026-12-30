import { ReactNode, useCallback, useEffect, useLayoutEffect, useRef } from 'react'
import { createPortal } from 'react-dom'
import { useStage } from './Stage'
import { t as tx } from '../i18n'

const KEY = 'rf.card.'
type Pos = { x: number; y: number }
const load = (id: string): Pos | null => { try { const v = JSON.parse(localStorage.getItem(KEY + id) ?? 'null'); return v && Number.isFinite(v.x) && Number.isFinite(v.y) ? v : null } catch { return null } }
const GAP = 4 // px kept between a card and the edge of its room
const MIN_PART = 150 // px: the least a card gets of the room beside the Start strip before it covers the strip instead
const STEP = 16 // px one arrow key moves a card (Shift: four times as far)

/** The one layer the cards float in: the whole page, fixed, in front of the stage and the panels, behind the dialogs and the tour. */
function layer(): HTMLElement {
  let e = document.getElementById('card-layer')
  if (!e) { e = document.createElement('div'); e.id = 'card-layer'; e.className = 'card-layer'; document.body.appendChild(e) }
  return e
}

const rectOf = (sel: string) => { const e = document.querySelector(sel); const r = e?.getBoundingClientRect(); return r && r.width > 0 && r.height > 0 ? r : null }

/**
 * Where a card may be: the viewport, except the header at the top and the tab bar and the status line at the bottom (a card never covers the way
 * to another tab or the status). With the tab bar at the top (landscape phone) the room starts below it.
 */
function room() {
  const vw = document.documentElement.clientWidth, vh = window.innerHeight
  let t = 0, b = vh
  const top = rectOf('.top'), tabs = rectOf('.tabs'), sbar = rectOf('.sbar')
  if (top) { if (top.top < vh / 2) t = Math.max(t, top.bottom); else b = Math.min(b, top.top) } // the header is the foot row on a phone held on its side
  if (tabs) { if (tabs.top < vh / 2) t = Math.max(t, tabs.bottom); else b = Math.min(b, tabs.top) }
  if (sbar) b = Math.min(b, sbar.top)
  return { l: 0, r: vw, t, b: Math.max(b, t + 120) }
}

/**
 * A card that floats over the page (ADR 0022, ADR 0046). This is the one container every card on the picture uses (slew pad, plate solve, Go to,
 * focuser, rotator, display, widgets, and any new one): wrap the content, give it an `id`, a `title` and an `onClose`, and it inherits everything below.
 *
 * - The title and the Close button sit in a vertical strip at the card's LEFT edge (40 px wide), so the content has the card's full height. The strip is
 *   the drag handle: a mouse or a finger drags it; with the handle focused the arrow keys move the card (Shift: further); a double tap or double click
 *   puts the card back where it opens; Escape or Close closes it.
 * - The card opens beside the rail (`home`), over the picture. When the picture is too short for it, it opens below the Start strip (or above it, where
 *   there is more room), as tall as that part and scrolling inside, so the picture and the Start button stay in view; drag it and it gets the whole room.
 * - It can be dragged anywhere over the page, but never off the screen and never over the header, the tab bar or the status line. Its content area is
 *   as tall as the room allows and scrolls inside the card when it is taller. The page itself never scrolls.
 * - Its place is remembered per card (localStorage `rf.card.<id>`) and re-fitted when the window, the rail or the card's size changes (rotating the phone).
 *
 * `extra` is kept for cards written against the earlier header (something to keep in view while collapsed); the strip has no room for it and cards no
 * longer collapse, so it is not shown: put a Stop in the content, where it scrolls into reach.
 */
export function PictureCard({ id, title, label, testId, onClose, children, home = 'left', escape = true, hidden = false }: { id: string; title: string; label?: string; testId?: string; onClose: () => void; children: ReactNode; /** accepted for older cards, not shown (see above) */ extra?: ReactNode; home?: 'left' | 'right'; escape?: boolean; /** stays mounted but not shown (the slew pad keeps its keys while closed) */ hidden?: boolean }) {
  const { el: stage, compact, opacity } = useStage()
  const ref = useRef<HTMLDivElement>(null)
  const user = useRef<Pos | null>(load(id)) // where the user put it, in page coordinates; null: where it opens
  const drag = useRef<{ dx: number; dy: number; x0: number; y0: number; t0: number; moved: boolean } | null>(null)
  const lastTap = useRef(0)

  useEffect(() => {
    if (!escape) return
    const k = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose() }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  }, [escape, onClose])

  const save = () => { try { if (user.current) localStorage.setItem(KEY + id, JSON.stringify(user.current)); else localStorage.removeItem(KEY + id) } catch { /* private mode */ } }

  /** Size the card to the room, then put it where it belongs, kept inside the room. Written straight to the element: it runs on every drag move. */
  const place = useCallback(() => {
    const el = ref.current
    if (!el || el.hidden) return
    const R = room()
    const s = stage?.getBoundingClientRect()
    el.style.setProperty('--card-max-h', `${R.b - R.t - 2 * GAP}px`)
    el.style.setProperty('--card-max-w', `${Math.min(R.r - R.l, s && s.width > 0 ? s.width : R.r - R.l) - 2 * GAP}px`)
    let c = el.getBoundingClientRect()
    const fit = (x: number, y: number) => ({ x: Math.round(Math.min(Math.max(R.l + GAP, x), R.r - GAP - c.width)), y: Math.round(Math.min(Math.max(R.t + GAP, y), R.b - GAP - c.height)) })
    let p: Pos
    if (user.current) p = fit(user.current.x, user.current.y)
    else {
      const x = s ? (home === 'left' ? s.left + GAP : s.right - GAP - c.width) : R.r - GAP - c.width
      let y = s ? s.bottom - GAP - c.height : R.b - GAP - c.height
      const strip = s ? rectOf('.strip') : null
      if (s && y < s.top && strip && strip.top >= s.bottom - 80) {
        // too tall for the picture: put it where the Start strip stays in view, in the larger free part of the room (below the strip, else above it),
        // as tall as that part and scrolling inside; with no such part of a useful size, over the strip (it can be dragged away)
        const below = { t: strip.bottom + GAP, h: R.b - GAP - (strip.bottom + GAP) }, above = { t: R.t + GAP, h: strip.top - GAP - (R.t + GAP) }
        const part = below.h >= c.height ? below : above.h >= c.height ? above : below.h >= above.h ? below : above
        if (part.h >= MIN_PART) {
          if (c.height > part.h) { el.style.setProperty('--card-max-h', `${part.h}px`); c = el.getBoundingClientRect() }
          y = part.t
        }
      }
      p = fit(x, y)
    }
    el.style.left = `${p.x}px`
    el.style.top = `${p.y}px`
    // a card that reaches beyond the picture lies over the panels (a short phone picture): their text would show through a see-through card, so it is solid there
    el.classList.toggle('solid', !(s && p.x >= s.left - 1 && p.y >= s.top - 1 && p.x + c.width <= s.right + 1 && p.y + c.height <= s.bottom + 1))
    el.style.visibility = 'visible'
  }, [stage, home])

  // placed before the first paint, and again whenever the window, the stage, the rest of the page or the card itself changes size
  useLayoutEffect(() => {
    place()
    const ro = new ResizeObserver(place)
    if (ref.current) ro.observe(ref.current)
    if (stage) ro.observe(stage)
    ro.observe(document.body)
    window.addEventListener('resize', place)
    window.visualViewport?.addEventListener('resize', place)
    return () => { ro.disconnect(); window.removeEventListener('resize', place); window.visualViewport?.removeEventListener('resize', place) }
  }, [place, stage, compact, hidden])

  const down = (e: React.PointerEvent) => {
    if ((e.target as HTMLElement).closest('.card-x') || e.button > 0) return
    const c = ref.current?.getBoundingClientRect()
    if (!c) return
    drag.current = { dx: e.clientX - c.left, dy: e.clientY - c.top, x0: e.clientX, y0: e.clientY, t0: Date.now(), moved: false }
    try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId) } catch { /* synthetic pointer */ }
  }
  const move = (e: React.PointerEvent) => {
    const d = drag.current
    if (!d) return
    if (!d.moved && Math.hypot(e.clientX - d.x0, e.clientY - d.y0) < 4) return // a tap is not a drag
    d.moved = true
    user.current = { x: e.clientX - d.dx, y: e.clientY - d.dy }
    place()
  }
  const up = (e: React.PointerEvent) => {
    const d = drag.current
    if (!d) return
    drag.current = null
    if (d.moved) { const c = ref.current?.getBoundingClientRect(); if (c) user.current = { x: c.left, y: c.top }; save(); return }
    // two quick taps (a finger has no double click on a handle that does not scroll): back to where it opens
    if (e.type === 'pointerup' && Date.now() - d.t0 < 400) {
      const now = Date.now()
      if (now - lastTap.current < 450) { user.current = null; save(); place(); lastTap.current = 0 } else lastTap.current = now
    }
  }
  const key = (e: React.KeyboardEvent) => {
    const d = e.shiftKey ? 4 * STEP : STEP
    const by = e.key === 'ArrowLeft' ? [-d, 0] : e.key === 'ArrowRight' ? [d, 0] : e.key === 'ArrowUp' ? [0, -d] : e.key === 'ArrowDown' ? [0, d] : null
    if (!by) return
    e.preventDefault()
    const c = ref.current?.getBoundingClientRect()
    if (!c) return
    user.current = { x: c.left + by[0], y: c.top + by[1] }
    place()
    const q = ref.current?.getBoundingClientRect()
    if (q) user.current = { x: q.left, y: q.top }
    save()
  }

  return createPortal(
    <div ref={ref} className={`solve-card pcard-${home}${compact ? ' compact' : ''}`} hidden={hidden} style={{ visibility: 'hidden', ...(opacity != null ? ({ '--hud-a': opacity } as React.CSSProperties) : {}) }} role="dialog" aria-label={label ?? title} data-testid={testId} onPointerDown={(e) => e.stopPropagation()} onPointerUp={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()} onWheel={(e) => e.stopPropagation()}>
      <div className="card-strip" onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up}>
        <button type="button" className="card-x" aria-label={tx('picturecard.close')} title={tx('picturecard.close')} onClick={onClose}>✕</button>
        <div className="card-handle" tabIndex={0} role="button" aria-label={tx('picturecard.move_label', { label: label ?? title })} aria-description={tx('picturecard.drag_or_use_the_arrow')} title={tx('picturecard.drag_to_move')} onKeyDown={key}>
          <span className="grip" aria-hidden="true">⋮⋮</span>
          <b>{title}</b>
        </div>
      </div>
      <div className="card-body">{children}</div>
    </div>,
    layer(),
  )
}
