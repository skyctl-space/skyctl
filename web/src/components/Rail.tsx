import { ReactNode, useEffect, useRef, useState } from 'react'
import { Status } from '../api'
import { useCard, openCard, closeCard, CardId } from '../pictureCard'
import { solveApplies } from './SolveOverlay'
import { t as tx } from '../i18n'

const I = (d: ReactNode) => <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{d}</svg>
const ICON = {
  slew: I(<><path d="M12 3v18M3 12h18" /><path d="M12 3l-2.5 2.5M12 3l2.5 2.5M12 21l-2.5-2.5M12 21l2.5-2.5M3 12l2.5-2.5M3 12l2.5 2.5M21 12l-2.5-2.5M21 12l-2.5 2.5" /></>),
  solve: I(<><path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z" /><path d="M19 17l.7 1.8 1.8.7-1.8.7L19 22l-.7-1.8-1.8-.7 1.8-.7z" /></>),
  goto: I(<><circle cx="12" cy="12" r="7" /><circle cx="12" cy="12" r="2" /><path d="M12 2v3M12 19v3M2 12h3M19 12h3" /></>),
  focus: I(<><circle cx="12" cy="12" r="3" /><path d="M4 8V4h4M20 8V4h-4M4 16v4h4M20 16v4h-4" /></>),
  filterwheel: I(<><circle cx="12" cy="12" r="8" /><circle cx="12" cy="5.5" r="1.6" /><circle cx="17.6" cy="15.2" r="1.6" /><circle cx="6.4" cy="15.2" r="1.6" /></>),
  flatcover: I(<><rect x="4" y="4" width="16" height="16" rx="2" /><path d="M4 12h16" /><path d="M9 8h6M9 16h6" opacity=".6" /></>),
  rotator: I(<><circle cx="12" cy="12" r="7.5" /><path d="M12 4.5V8M12 12l3.2-3.2" /><path d="M19.5 4.5v3.2h-3.2" /></>),
  zin: I(<><circle cx="11" cy="11" r="6.5" /><path d="M16 16l5 5M11 8v6M8 11h6" /></>),
  zout: I(<><circle cx="11" cy="11" r="6.5" /><path d="M16 16l5 5M8 11h6" /></>),
  stretch: I(<><path d="M3 20L9 18 14 6 21 4" /><path d="M3 21h18" opacity=".6" /></>),
  widgets: I(<><rect x="3" y="3" width="8" height="8" rx="1.5" /><rect x="13" y="3" width="8" height="8" rx="1.5" fill="currentColor" /><rect x="3" y="13" width="8" height="8" rx="1.5" fill="currentColor" /><rect x="13" y="13" width="8" height="8" rx="1.5" /></>),
  prominence: I(<><circle cx="12" cy="12" r="8" /><circle cx="12" cy="12" r="4.6" fill="currentColor" /></>),
  overlays: I(<><path d="M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12z" /><circle cx="12" cy="12" r="3" fill="currentColor" /></>),
  powerout: I(<><path d="M12 3v8" /><path d="M7 6.5a8 8 0 1 0 10 0" /></>),
  region: I(<><path d="M3 8V3h5M16 3h5v5M21 16v5h-5M8 21H3v-5" /><rect x="8" y="8" width="8" height="8" rx="1" fill="currentColor" /></>),
  tools: I(<><circle cx="6" cy="6" r="2" /><circle cx="18" cy="6" r="2" /><circle cx="6" cy="18" r="2" /><circle cx="18" cy="18" r="2" /><circle cx="12" cy="12" r="2" /></>),
  display: I(<><path d="M4 7h10M18 7h2M4 12h2M10 12h10M4 17h10M18 17h2" /><circle cx="16" cy="7" r="2" /><circle cx="8" cy="12" r="2" /><circle cx="16" cy="17" r="2" /></>),
}

interface Item { key: string; label: string; name?: string; icon: ReactNode; testId?: string; tour?: string; on?: boolean; why?: string | null; badge?: string | null; hidden?: boolean; /** on a narrow phone it sits under the Tools button, not on the rail */ rare?: boolean; press: () => void }

/**
 * The rail at the left of the picture: always there, one icon (and, where there is room, a word) for each panel and tool. A panel icon opens its
 * floating card or closes it again; Zoom and Stretch act at once. An icon that does not apply stays, greyed, and says why when it is touched.
 * When the rail is taller than its room it scrolls, and an arrow at the edge says that there is more.
 */
/** A phone in portrait: the rail has room for a handful of icons, so the rarely used ones sit under one Tools button. */
function useNarrow() {
  const q = tx('rail.max_width_699px_and_orientation')
  const [narrow, setNarrow] = useState(() => typeof window !== 'undefined' && window.matchMedia(q).matches)
  useEffect(() => {
    const m = window.matchMedia(q)
    const f = () => setNarrow(m.matches)
    m.addEventListener('change', f)
    return () => m.removeEventListener('change', f)
  }, [])
  return narrow
}

export function Rail({ status, zoom, zoomIn, zoomOut, stretch, toggleStretch, prominence, overlays, toggleOverlays, region }: { status: Status | null; zoom: number; zoomIn: () => void; zoomOut: () => void; stretch: boolean; toggleStretch: () => void; prominence: { on: boolean; why: string | null; toggle: () => void }; overlays: boolean; toggleOverlays: () => void; region: { why: string | null; start: () => void } }) {
  const [displayOpen] = useCard('display'), [slewOpen] = useCard('slew'), [solveOpen] = useCard('solve'), [gotoOpen] = useCard('goto'), [focusOpen] = useCard('focus'), [widgetsOpen] = useCard('widgets'), [rotatorOpen] = useCard('rotator'), [wheelOpen] = useCard('filterwheel'), [coverOpen] = useCard('flatcover'), [powerOpen] = useCard('powerout')
  const [note, setNote] = useState<string | null>(null)
  const narrow = useNarrow()
  const [toolsOpen, setToolsOpen] = useState(false)
  const toolsBox = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!toolsOpen) return
    const out = (e: PointerEvent) => { if (!toolsBox.current?.contains(e.target as Node)) setToolsOpen(false) }
    const esc = (e: KeyboardEvent) => { if (e.key === 'Escape') setToolsOpen(false) }
    document.addEventListener('pointerdown', out)
    document.addEventListener('keydown', esc)
    return () => { document.removeEventListener('pointerdown', out); document.removeEventListener('keydown', esc) }
  }, [toolsOpen])
  useEffect(() => { if (!note) return; const t = setTimeout(() => setNote(null), 5000); return () => clearTimeout(t) }, [note])
  const m = status?.mount
  const parked = m?.park === 'parked' || m?.park === 'parking'
  const g = status?.goto
  const toggle = (id: CardId, open: boolean) => () => { if (open) closeCard(id); else openCard(id) }
  const items: Item[] = [
    { key: 'slew', label: tx('rail.slew'), icon: ICON.slew, testId: 'slew-open', tour: 'slew', on: slewOpen, why: !m ? tx('rail.connect_the_mount_first_aim') : parked ? tx('rail.the_mount_is_parked') : null, press: toggle('slew', slewOpen) },
    { key: 'solve', rare: true, label: tx('rail.solve'), icon: ICON.solve, testId: 'solve-open', tour: 'solve', on: solveOpen, hidden: !solveApplies(status), badge: status?.solve?.phase === 'solved' && !status.solve.synced ? '✓' : status?.solve?.phase === 'solving' ? '…' : null, why: null, press: toggle('solve', solveOpen) },
    { key: 'goto', label: tx('rail.go_to'), icon: ICON.goto, testId: 'goto-open', tour: 'goto-rail', on: gotoOpen, why: !m ? tx('rail.connect_the_mount_first_aim') : null, badge: g ? (g.distance_deg != null ? (g.distance_deg < 1 ? `${(g.distance_deg * 60).toFixed(0)}′` : `${g.distance_deg.toFixed(0)}°`) : '…') : null, press: toggle('goto', gotoOpen) },
    { key: 'focus', label: tx('rail.focus'), icon: ICON.focus, testId: 'focus-open', tour: 'focuser-rail', on: focusOpen, why: status?.focuser ? null : tx('rail.no_focuser_zwo_eaf_is'), badge: status?.focuser?.moving ? '…' : null, press: toggle('focus', focusOpen) },
    // only while a rotator is connected: absent, not greyed, so the rail stays short for everyone else (the connection is on the Camera tab)
    { key: 'rotator', rare: true, label: tx('rail.rotator'), icon: ICON.rotator, testId: 'rotator-open', tour: 'rotator-rail', on: rotatorOpen, hidden: !status?.rotator, badge: status?.rotator?.moving ? '…' : null, why: null, press: toggle('rotator', rotatorOpen) },
    { key: 'filterwheel', rare: true, label: tx('rail.filters'), name: 'Filter wheel', icon: ICON.filterwheel, testId: 'filterwheel-open', tour: 'filterwheel-rail', on: wheelOpen, hidden: !status?.filter_wheel, badge: status?.filter_wheel?.moving ? '…' : null, why: null, press: toggle('filterwheel', wheelOpen) },
    { key: 'flatcover', rare: true, label: tx('rail.cover'), name: 'Flat cover', icon: ICON.flatcover, testId: 'flatcover-open', tour: 'flatcover-rail', on: coverOpen, hidden: !status?.flat_cover, badge: status?.flat_cover && (status.flat_cover.cap === 'moving' || status.flat_cover.target_open != null) ? '…' : null, why: null, press: toggle('flatcover', coverOpen) },
    { key: 'zin', label: tx('rail.zoom'), name: 'Zoom in', icon: ICON.zin, press: zoomIn },
    { key: 'zout', label: tx('rail.zoom_2'), name: 'Zoom out', icon: ICON.zout, why: zoom <= 1 ? tx('rail.the_picture_is_not_zoomed') : null, press: zoomOut },
    { key: 'stretch', label: tx('rail.stretch'), icon: ICON.stretch, on: stretch, press: toggleStretch },
    { key: 'prominence', rare: true, label: tx('rail.prominence'), icon: ICON.prominence, tour: 'prominence', on: prominence.on, why: prominence.why, press: prominence.toggle },
    { key: 'overlays', rare: true, label: tx('rail.overlays'), icon: ICON.overlays, on: overlays, press: toggleOverlays },
    { key: 'region', rare: true, label: tx('rail.region'), name: 'Region…', icon: ICON.region, why: region.why, press: region.start },
    // only on a box that declares 12 V ports: absent, not greyed, everywhere else (ADR 0095)
    { key: 'powerout', rare: true, label: tx('rail.power'), name: tx('powerout.title'), icon: ICON.powerout, testId: 'powerout-open', tour: 'powerout-rail', on: powerOpen, hidden: !status?.power_outputs, why: null, press: toggle('powerout', powerOpen) },
    { key: 'display', rare: true, label: tx('rail.display'), icon: ICON.display, testId: 'display-open', on: displayOpen, press: toggle('display', displayOpen) },
    { key: 'widgets', rare: true, label: tx('rail.widgets'), name: 'Overlay widgets', icon: ICON.widgets, testId: 'widgets-open', tour: 'widgets', on: widgetsOpen, press: toggle('widgets', widgetsOpen) },
  ]
  const box = useRef<HTMLDivElement>(null)
  const [more, setMore] = useState({ up: false, down: false })
  const measure = () => { const e = box.current; if (e) setMore({ up: e.scrollTop > 2, down: e.scrollTop + e.clientHeight < e.scrollHeight - 2 }) }
  useEffect(() => {
    measure()
    const e = box.current
    if (!e) return
    const ro = new ResizeObserver(measure)
    ro.observe(e)
    return () => ro.disconnect()
  }, [solveApplies(status), !!status?.rotator, !!status?.filter_wheel, !!status?.flat_cover, !!status?.power_outputs]) // eslint-disable-line react-hooks/exhaustive-deps
  const visible = items.filter((i) => !i.hidden)
  const main = narrow ? visible.filter((i) => !i.rare) : visible
  const tools = narrow ? visible.filter((i) => i.rare) : []
  const toolsActive = tools.some((i) => i.on)
  const toolsBadge = tools.some((i) => i.badge) ? '…' : null
  const btn = (i: Item, inMenu: boolean) => (
    <button
      key={i.key}
      type="button"
      className={`rail-btn${i.on ? ' on' : ''}${i.why ? ' off' : ''}`}
      data-testid={i.testId}
      data-tour={i.tour}
      aria-label={i.key === 'slew' ? tx('rail.slew_pad') : i.key === 'solve' ? tx('rail.plate_solve') : (i.name ?? i.label)}
      aria-pressed={['slew', 'solve', 'goto', 'focus', 'rotator', 'filterwheel', 'flatcover', 'powerout', 'stretch', 'widgets', 'prominence', 'overlays'].includes(i.key) ? !!i.on : undefined}
      aria-disabled={i.why ? true : undefined}
      title={i.why ? `${i.label}: ${i.why}` : i.label}
      onClick={() => { if (i.why) setNote(tx('rail.label_is_off_why', { label: i.label, why: i.why })); else { i.press(); if (inMenu) setToolsOpen(false) } }}
    >
      {i.icon}
      <span className="rail-label">{i.label}</span>
      {i.badge && <span className="rail-badge" aria-hidden="true">{i.badge}</span>}
    </button>
  )
  const scrollBy = (dy: number) => box.current?.scrollBy({ top: dy, behavior: 'smooth' })
  return (
    <nav className="rail" aria-label={tx('rail.picture_panels_and_tools')}>
      {more.up && <button type="button" className="rail-more up" aria-label={tx('rail.more_above_scroll_up')} onClick={() => scrollBy(-120)}>▲</button>}
      <div className="rail-list" ref={box} onScroll={measure}>
        {main.map((i) => btn(i, false))}
        {tools.length > 0 && (
          <button
            type="button"
            className={`rail-btn${toolsOpen || toolsActive ? ' on' : ''}`}
            data-testid="rail-tools"
            aria-label={tx('rail.more_tools')}
            aria-expanded={toolsOpen}
            title={tx('rail.more_tools_display_overlays_region')}
            onClick={() => setToolsOpen((o) => !o)}
          >
            {ICON.tools}
            <span className="rail-label">{tx('rail.tools')}</span>
            {toolsBadge && <span className="rail-badge" aria-hidden="true">{toolsBadge}</span>}
          </button>
        )}
      </div>
      {toolsOpen && tools.length > 0 && <div className="rail-tools" ref={toolsBox} role="group" aria-label={tx('rail.more_tools')}>{tools.map((i) => btn(i, true))}</div>}
      {more.down && <button type="button" className="rail-more down" aria-label={tx('rail.more_below_scroll_down')} onClick={() => scrollBy(120)}>▼</button>}
      {note && <div className="rail-note" role="status">{note}</div>}
    </nav>
  )
}
