import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { Box, fitInRoom, placeTourPanel, Pos } from '../tourPlace'
import tourData from '../content/tour.json'
import { Modal } from './Modal'
import { glossary as glossaryList, Rich } from './Term'
import type { TabId } from './StatusStrip'
import { marked, t as tx } from '../i18n'
import { LanguageButtons } from '../i18n/LanguageSwitch'
import { closeSettings, openSettings, parseHash } from '../boxsettings/route'
import { closeSky, openSky, parseSkyHash } from '../sky/route'

export interface TourStep { id: string; title: string; text: string; target?: string; tab?: string; /** a step inside Settings: the section to open on entering (the dialog is closed again when the step is left, and at the end of the tour) */ settings?: string; /** a step inside the Sky sheet: the sheet is opened on entering (and closed again when the step is left and at the end of the tour) */ sky?: boolean; /** what has to be true for the control to be on the screen */ needs?: string }
export interface TourLevel { id: string; title: string; goal: string; needs: string; steps: TourStep[] }
export interface TourChoice { id: string; label: string; levels: string[] }
const localLevel = (l: TourLevel): TourLevel => ({
  ...l,
  title: tx(`tour.level.${l.id}.title`),
  goal: tx(`tour.level.${l.id}.goal`),
  needs: tx(`tour.level.${l.id}.needs`),
  steps: l.steps.map((s) => ({ ...s, title: tx(`tour.step.${l.id}.${s.id}.title`), text: tx(`tour.step.${l.id}.${s.id}.text`), needs: s.needs ? tx(`tour.step.${l.id}.${s.id}.needs`) : undefined })),
})
/** The guides in the language of the page (the English is content/tour.json; a translation is read by key: see i18n/contentKeys.mjs). */
export const levels = (): TourLevel[] => (tourData.levels as TourLevel[]).map(localLevel)
export const choices = (): TourChoice[] => (tourData.intro.choices as TourChoice[]).map((c) => ({ ...c, label: tx(`tour.choice.${c.id}`) }))
export const introTitle = () => tx('tour.intro.title')

export const levelsFor = (ids: string[]): TourLevel[] => ids.map((id) => levels().find((l) => l.id === id)).filter((l): l is TourLevel => !!l)

/**
 * The guided tour: the screen dims, the control being explained is lit, and a caption sits on the other half of the screen. A step that
 * lives on another tab switches to it first. A target that is not on screen (no camera yet, a section the profile hides) leaves the
 * caption in the middle, still readable. Escape, Skip or Close ends it. The panel opens on the side of the lit control that has room (never over it),
 * can be dragged by its handle (a mouse, a finger, or the arrow keys with the handle focused; a double tap puts it back) and keeps the place the user gave it
 * for the rest of the tour; it stays between the header's bottom and the tab bar and status line, so it never covers the way to another tab.
 */
const GAP = 10, PAD = 6, STEP = 16, MIN_NARROW = 300
/** Scrolls the panels that hold the control (the nearest scrollable ancestors) and never the document: scrollIntoView would also move the page (#459, ADR 0022). */
function showInScroller(el: HTMLElement, block: 'start' | 'center') {
  for (let p = el.parentElement; p && p !== document.body && p !== document.documentElement; p = p.parentElement) {
    if (p.scrollHeight <= p.clientHeight + 1 || !/(auto|scroll)/.test(getComputedStyle(p).overflowY)) continue
    const pr = p.getBoundingClientRect(), r = el.getBoundingClientRect()
    const delta = block === 'start' ? r.top - pr.top : r.top - pr.top - (p.clientHeight - r.height) / 2
    p.scrollTo({ top: p.scrollTop + delta })
  }
}
const rectOf =(sel: string) => { const r = document.querySelector(sel)?.getBoundingClientRect(); return r && r.width > 0 && r.height > 0 ? r : null }
/** Where the panel may be: the viewport, except the tab bar and the status line (at the top in a landscape phone the room starts below the tab bar). */
function tourRoom(): Box {
  const vh = window.innerHeight
  let t = 0, b = vh
  const tabs = rectOf('.tabs'), sbar = rectOf('.sbar')
  if (tabs) { if (tabs.top < vh / 2) t = Math.max(t, tabs.bottom); else b = Math.min(b, tabs.top) }
  if (sbar) b = Math.min(b, sbar.top)
  return { l: 0, r: document.documentElement.clientWidth, t, b: Math.max(b, t + 160) }
}

export function Tour({ levels, setTab, onLevelDone, onClose }: { levels: TourLevel[]; setTab: (t: TabId) => void; onLevelDone: (id: string) => void; onClose: () => void }) {
  const flat = useMemo(() => levels.flatMap((l) => l.steps.map((s, i) => ({ level: l, step: s, first: i === 0, last: i === l.steps.length - 1 }))), [levels])
  const [i, setI] = useState(0)
  const cur = flat[i]
  const [rect, setRect] = useState<{ top: number; left: number; width: number; height: number } | null>(null)
  const [missing, setMissing] = useState(false) // the control was looked for and is not on the screen (no camera, no mount, tracking off)
  const next = useRef<HTMLButtonElement>(null)
  // on a phone the rarely used rail items sit under the Tools button: a step that points at one opens it, and keeps it open while the step shows
  const triedTools = useRef(false)
  const viaTools = useRef(false)
  const openTools = () => {
    const t = document.querySelector<HTMLElement>("[data-testid='rail-tools']")
    if (t && t.getAttribute('aria-expanded') !== 'true') { t.click(); return true }
    return false
  }
  const find = () => (cur.step.target ? document.querySelector<HTMLElement>(cur.step.target) : null)
  // sections the tour opened to show what is inside: put back as they were when the step is left
  const opened = useRef<HTMLDetailsElement[]>([])
  const restore = () => { opened.current.forEach((d) => { d.open = false }); opened.current = [] }
  const openIt = (el: HTMLElement) => {
    for (let n: HTMLElement | null = el; n; n = n.parentElement) {
      if (n instanceof HTMLDetailsElement && !n.open) { n.open = true; opened.current.push(n) }
    }
  }
  /** The control's box on the screen; a tall one (an opened section) is shown by its top part, so the caption has room. */
  const measure = (el: HTMLElement) => {
    const r = el.getBoundingClientRect()
    return { top: r.top, left: r.left, width: r.width, height: Math.min(r.height, Math.round(window.innerHeight * 0.55)) }
  }
  useEffect(() => restore, []) // eslint-disable-line react-hooks/exhaustive-deps
  // a step inside Settings opens it at its section and closes it again when the step is left; the tour never leaves Settings open at its end
  const settingsByTour = useRef(false)
  const closeTourSettings = () => { if (settingsByTour.current) { settingsByTour.current = false; closeSettings() } }
  useEffect(() => closeTourSettings, []) // eslint-disable-line react-hooks/exhaustive-deps
  // a step inside the Sky sheet opens it, and the tour closes it again when the step is left (the sheet was not open before the tour: it is not left open after it)
  const skyByTour = useRef(false)
  const closeTourSky = () => { if (skyByTour.current) { skyByTour.current = false; closeSky() } }
  useEffect(() => closeTourSky, []) // eslint-disable-line react-hooks/exhaustive-deps

  // a step on another tab switches to it, then waits for the control to appear
  useEffect(() => {
    restore()
    if (cur.step.settings) {
      const open = parseHash(window.location.hash) !== null
      if (!settingsByTour.current && open) { /* Settings was open before the tour: leave it as it is */ }
      else { openSettings(cur.step.settings, null, { replace: open }); settingsByTour.current = true }
    } else closeTourSettings()
    if (cur.step.sky) {
      if (!skyByTour.current && !parseSkyHash(window.location.hash)) { openSky(); skyByTour.current = true }
    } else closeTourSky()
    if (cur.step.tab) setTab(cur.step.tab as TabId)
    setRect(null)
    setMissing(false)
    triedTools.current = false
    viaTools.current = false
    let tries = 0
    const look = () => {
      const el = find()
      if (!(el && el.getBoundingClientRect().width > 0) && !triedTools.current) {
        triedTools.current = true
        if (openTools()) return false // look again in a moment: the menu has to draw
      }
      if (el && el.getBoundingClientRect().width > 0) {
        viaTools.current = triedTools.current
        openIt(el) // a collapsed section opens, so what the step explains is on the screen
        showInScroller(el, el.getBoundingClientRect().height > window.innerHeight * 0.5 ? 'start' : 'center')
        setRect(measure(el))
        return true
      }
      return false
    }
    if (!cur.step.target || look()) return
    const t = window.setInterval(() => { if (look()) window.clearInterval(t); else if (++tries > 12) { window.clearInterval(t); setMissing(true) } }, 80)
    return () => window.clearInterval(t)
  }, [i]) // eslint-disable-line react-hooks/exhaustive-deps

  // follow the control when the window changes or the panel scrolls
  useEffect(() => {
    const upd = () => {
      const el = find()
      const ok = !!el && el.getBoundingClientRect().width > 0
      if (!ok && viaTools.current) openTools() // the menu closed (a tap on the caption): open it again
      setRect(ok ? measure(el!) : null)
      if (ok) { openIt(el!); setMissing(false) } // it came late (a slow screen): show it after all
    }
    window.addEventListener('resize', upd)
    window.addEventListener('scroll', upd, true)
    const again = window.setInterval(() => { if (cur.step.target) upd() }, 300)
    return () => { window.removeEventListener('resize', upd); window.removeEventListener('scroll', upd, true); window.clearInterval(again) }
  }, [i, missing]) // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => { next.current?.focus({ preventScroll: true }) }, [i])

  const go = (d: number) => {
    if (d > 0 && cur.last) onLevelDone(cur.level.id)
    const n = i + d
    if (n < 0) return
    if (n >= flat.length) { onClose(); return }
    setI(n)
  }
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.target as Element | null)?.closest?.('.tour-handle') && e.key.startsWith(tx('tour.arrow'))) return // the handle's arrow keys move the panel
      if (e.key === 'Escape') { e.preventDefault(); onClose() }
      else if (e.key === 'ArrowRight') { e.preventDefault(); go(1) }
      else if (e.key === 'ArrowLeft') { e.preventDefault(); go(-1) }
    }
    document.addEventListener('keydown', key)
    return () => document.removeEventListener('keydown', key)
  })

  // the panel: placed away from the lit control, or where the user put it
  const panel = useRef<HTMLDivElement>(null)
  const user = useRef<Pos | null>(null) // where the user dragged it to (kept across steps); null: the default place
  const drag = useRef<{ dx: number; dy: number; x0: number; y0: number; t0: number; moved: boolean } | null>(null)
  const lastTap = useRef(0)
  const latest = useRef({ rect, middle: false })
  latest.current = { rect, middle: !cur.step.target || missing }
  const place = useCallback(() => {
    const el = panel.current
    if (!el) return
    const R = tourRoom()
    el.style.setProperty('--tour-max-h', `${R.b - R.t - 2 * GAP}px`)
    el.style.width = '' // the width the style sheet gives it; narrowed below only when that is the one way to keep clear of the lit control
    let c = el.getBoundingClientRect()
    let size = { w: c.width, h: c.height }
    const r = latest.current.rect
    const target: Box | null = r ? { l: r.left - PAD, t: r.top - PAD, r: r.left + r.width + PAD, b: r.top + r.height + PAD } : null
    const fallback = latest.current.middle ? 'middle' : 'bottom'
    let p = user.current ? fitInRoom(user.current, size, R, GAP) : placeTourPanel(target, size, R, GAP, fallback)
    // A big lit control in the middle of a wide screen (a section of Settings) leaves no free place for the whole panel, but there is room beside it for a
    // narrower one: the panel is made that wide, rather than covering a strip of what it explains.
    if (target && !user.current && p.x < target.r && p.x + size.w > target.l && p.y < target.b && p.y + size.h > target.t) {
      const side = Math.max(target.l - GAP - (R.l + GAP), R.r - GAP - (target.r + GAP))
      if (side >= MIN_NARROW && side < size.w) {
        el.style.width = `${Math.floor(side)}px`
        c = el.getBoundingClientRect()
        size = { w: c.width, h: c.height }
        p = placeTourPanel(target, size, R, GAP, fallback)
      }
    }
    el.style.left = `${p.x}px`
    el.style.top = `${p.y}px`
    el.style.visibility = 'visible'
  }, [])
  useLayoutEffect(() => { place() }, [place, rect, i, missing])
  useLayoutEffect(() => {
    const ro = new ResizeObserver(place)
    if (panel.current) ro.observe(panel.current)
    window.addEventListener('resize', place)
    window.visualViewport?.addEventListener('resize', place)
    return () => { ro.disconnect(); window.removeEventListener('resize', place); window.visualViewport?.removeEventListener('resize', place) }
  }, [place])

  const down = (e: React.PointerEvent) => {
    if (e.button > 0) return
    const c = panel.current?.getBoundingClientRect()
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
    if (d.moved) { const c = panel.current?.getBoundingClientRect(); if (c) user.current = { x: c.left, y: c.top }; return }
    // two quick taps: back to the default place
    if (e.type === 'pointerup' && Date.now() - d.t0 < 400) {
      const now = Date.now()
      if (now - lastTap.current < 450) { user.current = null; place(); lastTap.current = 0 } else lastTap.current = now
    }
  }
  const handleKey = (e: React.KeyboardEvent) => {
    const d = e.shiftKey ? 4 * STEP : STEP
    const by = e.key === 'ArrowLeft' ? [-d, 0] : e.key === 'ArrowRight' ? [d, 0] : e.key === 'ArrowUp' ? [0, -d] : e.key === 'ArrowDown' ? [0, d] : null
    if (!by) return
    e.preventDefault()
    const c = panel.current?.getBoundingClientRect()
    if (!c) return
    user.current = { x: c.left + by[0], y: c.top + by[1] }
    place()
    const q = panel.current?.getBoundingClientRect()
    if (q) user.current = { x: q.left, y: q.top }
  }
  const pad = PAD
  return (
    <div className="tour" role="dialog" aria-modal="true" aria-label={tx('tour.title_step_title2', { title: cur.level.title, title2: cur.step.title })}>
      <div className={`tour-block ${rect ? '' : 'dim'}`} />
      {rect && <div className="tour-hole" style={{ top: rect.top - pad, left: rect.left - pad, width: rect.width + 2 * pad, height: rect.height + 2 * pad }} />}
      <div ref={panel} className="tour-card" style={{ visibility: 'hidden' }}>
        <div className="tour-bar">
          <button type="button" className="tour-handle tour-head" aria-label={tx('tour.move_this_guide_panel')} aria-description={tx('tour.drag_or_use_the_arrow')} title={tx('tour.drag_to_move')} onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up} onKeyDown={handleKey}>
            <span className="grip" aria-hidden="true">⋮⋮</span><span className="tour-lvl">{cur.level.title}</span><span>{i + 1} / {flat.length}</span>
          </button>
          <button type="button" className="tour-x" aria-label={tx('tour.close_the_guide')} title={tx('tour.close_the_guide')} onClick={onClose}>✕</button>
        </div>
        <h2>{cur.step.title}</h2>
        <p aria-live="polite"><Rich text={cur.step.text} /></p>
        {missing && cur.step.target && <p className="tour-missing">{tx('tour.not_on_the_screen_right')}{cur.step.needs ? tx('tour.it_appears_once_needs', { needs: cur.step.needs }) : ''}.</p>}
        <div className="tour-btns">
          <button type="button" className="quiet" onClick={onClose}>{tx('tour.skip')}</button>
          <span className="grow" />
          <button type="button" disabled={i === 0} onClick={() => go(-1)}>{tx('tour.back')}</button>
          <button type="button" ref={next} className="primary" onClick={() => go(1)}>{i === flat.length - 1 ? tx('tour.done') : tx('tour.next')}</button>
        </div>
      </div>
    </div>
  )
}

/** First run: what do you want to do today? Each choice starts the matching levels. */
export function FirstRun({ onPick, onSkip }: { onPick: (levels: TourLevel[]) => void; onSkip: () => void }) {
  return (
    <Modal title={tx('tour.welcome_to_skyctl')} onClose={onSkip}>
      <div className="modal-body">
      <p>{tx('tour.intro_title_a_short_guided', { INTRO_TITLE: introTitle() })}</p>
      <LanguageButtons />
      <div className="tour-choices">
        {choices().map((c) => <button type="button" key={c.id} className={c.id === 'record' ? 'primary' : ''} onClick={() => onPick(levelsFor(c.levels))}>{c.label}</button>)}
      </div>
      <p className="hint-text">{tx('tour.you_can_start_any_guide')}</p>
      <button type="button" className="quiet" onClick={onSkip}>{tx('tour.not_now')}</button>
      </div>
    </Modal>
  )
}

/** The ? button's sheet: the guides in order of complexity with ticks for the ones done, and the glossary. */
export function GuidesMenu({ done, onStart, onClose }: { done: string[]; onStart: (levels: TourLevel[]) => void; onClose: () => void }) {
  const [q, setQ] = useState('')
  const [glossary, setGlossary] = useState(false)
  const terms = glossaryList().filter((g) => !q || (g.term + ' ' + g.short).toLowerCase().includes(q.toLowerCase())).sort((a, b) => a.term.localeCompare(b.term))
  return (
    <Modal title={glossary ? tx('tour.glossary') : tx('tour.guides')} onClose={onClose}>
      <div className="modal-body">
      {!glossary ? (
        <>
          <p className="hint-text">{tx('tour.in_order_of_complexity_each')}</p>
          <ol className="guide-list">
            {levels().map((l, n) => (
              <li key={l.id}>
                <button type="button" onClick={() => onStart([l])}>
                  <span className="g-n" aria-hidden="true">{done.includes(l.id) ? '✓' : n + 1}</span>
                  <span className="g-main"><b>{l.title}</b><span>{l.goal}</span><span className="muted">{tx('tour.needs_needs_length_steps', { needs: l.needs, length: l.steps.length })}{done.includes(l.id) ? tx('tour.done_2') : ''}</span></span>
                </button>
              </li>
            ))}
          </ol>
          <button type="button" onClick={() => setGlossary(true)}>{tx('tour.glossary_of_terms')}</button>
        </>
      ) : (
        <>
          <input type="search" className="fm-find" placeholder={tx('tour.find_a_term')} aria-label={tx('tour.find_a_term')} value={q} onChange={(e) => setQ(e.target.value)} />
          <dl className="glossary">{terms.map((g) => <div key={g.id}><dt>{g.term}</dt><dd>{marked(g.short)}</dd></div>)}</dl>
          <button type="button" onClick={() => setGlossary(false)}>{tx('tour.back_to_the_guides')}</button>
        </>
      )}
      </div>
    </Modal>
  )
}
