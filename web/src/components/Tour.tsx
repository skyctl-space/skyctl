import { useEffect, useMemo, useRef, useState } from 'react'
import tourData from '../content/tour.json'
import { Modal } from './Modal'
import { GLOSSARY, Rich } from './Term'
import type { TabId } from './StatusStrip'

export interface TourStep { id: string; title: string; text: string; target?: string; tab?: string; /** what has to be true for the control to be on the screen */ needs?: string }
export interface TourLevel { id: string; title: string; goal: string; needs: string; steps: TourStep[] }
export interface TourChoice { id: string; label: string; levels: string[] }
export const LEVELS = tourData.levels as TourLevel[]
export const CHOICES = tourData.intro.choices as TourChoice[]
export const INTRO_TITLE = tourData.intro.title

export const levelsFor = (ids: string[]): TourLevel[] => ids.map((id) => LEVELS.find((l) => l.id === id)).filter((l): l is TourLevel => !!l)

/**
 * The guided tour: the screen dims, the control being explained is lit, and a caption sits on the other half of the screen. A step that
 * lives on another tab switches to it first. A target that is not on screen (no camera yet, a section the profile hides) leaves the
 * caption in the middle, still readable. Escape or Skip ends it.
 */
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

  // a step on another tab switches to it, then waits for the control to appear
  useEffect(() => {
    restore()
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
        el.scrollIntoView({ block: el.getBoundingClientRect().height > window.innerHeight * 0.5 ? 'start' : 'center' })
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

  useEffect(() => { next.current?.focus() }, [i])

  const go = (d: number) => {
    if (d > 0 && cur.last) onLevelDone(cur.level.id)
    const n = i + d
    if (n < 0) return
    if (n >= flat.length) { onClose(); return }
    setI(n)
  }
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') { e.preventDefault(); onClose() }
      else if (e.key === 'ArrowRight') { e.preventDefault(); go(1) }
      else if (e.key === 'ArrowLeft') { e.preventDefault(); go(-1) }
    }
    document.addEventListener('keydown', key)
    return () => document.removeEventListener('keydown', key)
  })

  const lower = rect ? rect.top + rect.height / 2 > window.innerHeight / 2 : false
  const pad = 6
  return (
    <div className="tour" role="dialog" aria-modal="true" aria-label={`${cur.level.title}, step ${cur.step.title}`}>
      <div className={`tour-block ${rect ? '' : 'dim'}`} />
      {rect && <div className="tour-hole" style={{ top: rect.top - pad, left: rect.left - pad, width: rect.width + 2 * pad, height: rect.height + 2 * pad }} />}
      <div className={`tour-card ${rect ? (lower ? 'at-top' : 'at-bottom') : cur.step.target ? 'at-bottom' : 'at-mid'}`}>
        <div className="tour-head"><span>{cur.level.title}</span><span>{i + 1} / {flat.length}</span></div>
        <h2>{cur.step.title}</h2>
        <p aria-live="polite"><Rich text={cur.step.text} /></p>
        {missing && cur.step.target && <p className="tour-missing">Not on the screen right now{cur.step.needs ? `: it appears once ${cur.step.needs}` : ''}.</p>}
        <div className="tour-btns">
          <button type="button" className="quiet" onClick={onClose}>Skip</button>
          <span className="grow" />
          <button type="button" disabled={i === 0} onClick={() => go(-1)}>Back</button>
          <button type="button" ref={next} className="primary" onClick={() => go(1)}>{i === flat.length - 1 ? 'Done' : 'Next'}</button>
        </div>
      </div>
    </div>
  )
}

/** First run: what do you want to do today? Each choice starts the matching levels. */
export function FirstRun({ onPick, onSkip }: { onPick: (levels: TourLevel[]) => void; onSkip: () => void }) {
  return (
    <Modal title="Welcome to RustFlare" onClose={onSkip}>
      <div className="modal-body">
      <p>{INTRO_TITLE} A short guided tour shows only what you need for it.</p>
      <div className="tour-choices">
        {CHOICES.map((c) => <button type="button" key={c.id} className={c.id === 'record' ? 'primary' : ''} onClick={() => onPick(levelsFor(c.levels))}>{c.label}</button>)}
      </div>
      <p className="hint-text">You can start any guide later from the ? in the header.</p>
      <button type="button" className="quiet" onClick={onSkip}>Not now</button>
      </div>
    </Modal>
  )
}

/** The ? button's sheet: the guides in order of complexity with ticks for the ones done, and the glossary. */
export function GuidesMenu({ done, onStart, onClose }: { done: string[]; onStart: (levels: TourLevel[]) => void; onClose: () => void }) {
  const [q, setQ] = useState('')
  const [glossary, setGlossary] = useState(false)
  const terms = GLOSSARY.filter((g) => !q || (g.term + ' ' + g.short).toLowerCase().includes(q.toLowerCase())).sort((a, b) => a.term.localeCompare(b.term))
  return (
    <Modal title={glossary ? 'Glossary' : 'Guides'} onClose={onClose}>
      <div className="modal-body">
      {!glossary ? (
        <>
          <p className="hint-text">In order of complexity. Each one needs only the ones it names.</p>
          <ol className="guide-list">
            {LEVELS.map((l, n) => (
              <li key={l.id}>
                <button type="button" onClick={() => onStart([l])}>
                  <span className="g-n" aria-hidden="true">{done.includes(l.id) ? '✓' : n + 1}</span>
                  <span className="g-main"><b>{l.title}</b><span>{l.goal}</span><span className="muted">Needs {l.needs} · {l.steps.length} steps{done.includes(l.id) ? ' · done' : ''}</span></span>
                </button>
              </li>
            ))}
          </ol>
          <button type="button" onClick={() => setGlossary(true)}>Glossary of terms</button>
        </>
      ) : (
        <>
          <input type="search" className="fm-find" placeholder="Find a term" aria-label="Find a term" value={q} onChange={(e) => setQ(e.target.value)} />
          <dl className="glossary">{terms.map((g) => <div key={g.id}><dt>{g.term}</dt><dd>{g.short}</dd></div>)}</dl>
          <button type="button" onClick={() => setGlossary(false)}>Back to the guides</button>
        </>
      )}
      </div>
    </Modal>
  )
}
