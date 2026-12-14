import { ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import glossary from '../content/glossary.json'
import { t as tx } from '../i18n'

export interface GlossaryEntry { id: string; term: string; short: string }
export const GLOSSARY = glossary as GlossaryEntry[]
const BY_ID = new Map(GLOSSARY.map((g) => [g.id, g]))

/**
 * A word the app uses that a newcomer may not know, with a small i after it: tap it for a one-sentence meaning. The words come from
 * one list (content/glossary.json), the same one the guided tour and the manual's glossary page use.
 *
 * The bubble is drawn on the page itself (a portal), not inside whatever the word is in: a card or overlay with a CSS transform would
 * otherwise become the reference of its fixed position and the bubble would land anywhere.
 */
export function Term({ id, children }: { id: string; children?: ReactNode }) {
  const e = BY_ID.get(id)
  const [open, setOpen] = useState(false)
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null)
  const button = useRef<HTMLButtonElement>(null)
  const bubble = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    const away = (ev: Event) => {
      const t = ev.target as Node
      if (!button.current?.contains(t) && !bubble.current?.contains(t)) setOpen(false)
    }
    const esc = (ev: KeyboardEvent) => { if (ev.key === 'Escape') { ev.stopPropagation(); setOpen(false); button.current?.focus() } }
    document.addEventListener('pointerdown', away)
    document.addEventListener('keydown', esc, true)
    const close = () => setOpen(false)
    window.addEventListener('resize', close)
    return () => { document.removeEventListener('pointerdown', away); document.removeEventListener('keydown', esc, true); window.removeEventListener('resize', close) }
  }, [open])

  useLayoutEffect(() => {
    if (!open || !button.current) { setPos(null); return }
    const r = button.current.getBoundingClientRect()
    const w = Math.min(320, window.innerWidth - 16)
    const h = bubble.current?.offsetHeight ?? 110
    const left = Math.max(8, Math.min(r.left + r.width / 2 - w / 2, window.innerWidth - w - 8))
    const below = r.bottom + 4 + h < window.innerHeight
    setPos({ left, top: below ? r.bottom + 4 : Math.max(8, r.top - 4 - h) })
  }, [open])

  if (!e) return <>{children}</>
  return (
    <span className="term">
      {children ?? e.term}
      <button ref={button} type="button" className="term-i" aria-label={tx('term.what_is_term', { term: e.term })} aria-expanded={open} onClick={(ev) => { ev.preventDefault(); ev.stopPropagation(); setOpen(!open) }}><span aria-hidden="true">i</span></button>
      {open && createPortal(
        <div ref={bubble} className="term-bubble" role="dialog" aria-label={e.term} style={pos ? { top: pos.top, left: pos.left } : { visibility: 'hidden', top: 0, left: 0 }}>
          <b>{e.term}</b>
          <p>{e.short}</p>
        </div>,
        document.body,
      )}
    </span>
  )
}

/** Text with `[[id]]` or `[[id|words shown]]` marks turned into Terms. */
export function Rich({ text }: { text: string }) {
  const parts = text.split(/(\[\[[a-z0-9-]+(?:\|[^\]]+)?\]\])/g)
  return <>{parts.map((p, i) => {
    const m = /^\[\[([a-z0-9-]+)(?:\|([^\]]+))?\]\]$/.exec(p)
    if (!m) return p
    return <Term key={i} id={m[1]}>{m[2] ?? BY_ID.get(m[1])?.term.toLowerCase() ?? m[1]}</Term>
  })}</>
}
