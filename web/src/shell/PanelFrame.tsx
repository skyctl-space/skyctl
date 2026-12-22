import { Component, ReactNode, useEffect, useRef, useState } from 'react'
import { t } from '../i18n'
import { ToneIcon } from '../components/ui'
import type { PanelCtx, PanelSpec } from './types'

/** A panel body that throws stops only its own frame (C.8). */
class Boundary extends Component<{ children: ReactNode }, { error: string | null }> {
  state = { error: null as string | null }
  static getDerivedStateFromError(e: Error) { return { error: e.message } }
  render() {
    return this.state.error === null ? this.props.children : (
      <div className="pf-state" role="alert"><p>{t('shell.panel_stopped')}</p><p className="hint-text">{this.state.error}</p>
        <button type="button" onClick={() => this.setState({ error: null })}>{t('shell.reload_panel')}</button></div>
    )
  }
}

export interface MenuItem { id: string; label: string; go: () => void }

/** The one menu button of a panel's header: every layout action has its entry here, so nothing needs a drag (B.5). */
export function PanelMenu({ title, items }: { title: string; items: MenuItem[] }) {
  const [open, setOpen] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!open) return
    const away = (e: Event) => { if (!box.current?.contains(e.target as Node)) setOpen(false) }
    const esc = (e: KeyboardEvent) => { if (e.key === 'Escape') { setOpen(false); box.current?.querySelector('button')?.focus() } }
    document.addEventListener('pointerdown', away); document.addEventListener('keydown', esc)
    return () => { document.removeEventListener('pointerdown', away); document.removeEventListener('keydown', esc) }
  }, [open])
  if (!items.length) return null
  // near the bottom of the screen the list opens upward, so it is never cut
  const up = open && (box.current?.getBoundingClientRect().bottom ?? 0) > window.innerHeight / 2
  return (
    <div className="pf-menu" ref={box}>
      <button type="button" className="pf-more" aria-haspopup="menu" aria-expanded={open} aria-label={t('shell.panel_menu', { panel: title })} onClick={() => setOpen(!open)}>⋯</button>
      {open && (
        <div className={`pf-pop${up ? ' up' : ''}`} role="menu" data-scrolls="">
          {items.map((i) => <button key={i.id} type="button" role="menuitem" data-testid={`pm-${i.id}`} onClick={() => { setOpen(false); i.go() }}>{i.label}</button>)}
        </div>
      )}
    </div>
  )
}

/** The body of a panel with the states the frame draws (empty, grey, busy, stale), so no panel draws its own. */
export function PanelBody({ spec, ctx }: { spec: PanelSpec; ctx: PanelCtx }) {
  const s = spec.state(ctx)
  return (
    <div className={`pf-body${ctx.link.state === 'lost' ? ' stale' : ''}`} data-scrolls="">
      <Boundary>
        {s.kind === 'empty' && <div className="pf-state"><p data-why="">{t(s.text.key, s.text.params)}</p>{s.next && <button type="button" onClick={s.next.go}>{t(s.next.label.key, s.next.label.params)}</button>}</div>}
        {s.kind === 'grey' && <p className="pf-why" data-why="">{t(s.reason.key, s.reason.params)}</p>}
        {s.kind === 'busy' && <p className="pf-why">{t(s.what.key, s.what.params)}</p>}
        {(s.kind === 'ready' || s.kind === 'grey') && spec.render(ctx)}
      </Boundary>
    </div>
  )
}

export function summaryOf(spec: PanelSpec, ctx: PanelCtx): string {
  if (ctx.link.state === 'lost') return t('shell.stale')
  const s = spec.summary?.({ status: ctx.status })
  return s ? t(s.text.key, s.text.params) : ''
}

/**
 * The state badge of a card's header (cohesion K3): the panel's one-line summary as a pill, with a shape when the panel gave it a tone
 * (a state is never a colour alone). A lost link says so in the same place.
 */
export function SummaryBadge({ spec, ctx }: { spec: PanelSpec; ctx: PanelCtx }) {
  const lost = ctx.link.state === 'lost'
  const s = lost ? null : spec.summary?.({ status: ctx.status })
  const text = summaryOf(spec, ctx)
  if (!text) return <span className="pf-sum" />
  const tone = lost ? 'warn' : s?.tone
  return (
    <span className="pf-sum"><span className={`badge${tone ? ` ${tone}` : ''}`} data-testid="pf-badge" data-tone={tone ?? 'plain'}>
      {tone && <ToneIcon tone={tone} size={12} />}<span className="badge-text">{text}</span>
    </span></span>
  )
}
