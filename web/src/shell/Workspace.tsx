import type { ReactNode } from 'react'
import { Icon } from './icons'
import { setColumn, useColumnChoice } from './column'
import { usePictureFocus } from './pictureMode'
import { Term } from '../components/Term'
import { useLayoutEffect, useRef, useState } from 'react'
import { t } from '../i18n'
import { PanelBody, PanelMenu, SummaryBadge, type MenuItem } from './PanelFrame'
import { mapOnlyFoot, panelById, runBarSlot, toolbarFor, toolbarSlotFor } from './registry'
import { resolve, rightRange, type LayoutApi, type Placed } from './layout'
import type { PanelCtx, PlaceId, Region } from './types'

type Ctx = Omit<PanelCtx, 'region'>
const FLOATS = { tablet: 1, laptop: 3, desktop: 3, phone: 0 } as const

interface Stack { id: string; region: Region; panels: Placed[] }
function stacks(placed: Placed[]): Stack[] {
  const out = new Map<string, Stack>()
  for (const p of placed) {
    const k = `${p.region}/${p.stack}`
    if (!out.has(k)) out.set(k, { id: p.stack, region: p.region, panels: [] })
    out.get(k)!.panels.push(p)
  }
  return [...out.values()]
}

/** The workspace area: the toolbar, the dock regions `main` and `right`, and the floating layer clipped to the area (B.4, B.5). */
export function Workspace({ place, ctx, layout, cover, instead, without }: { place: PlaceId; ctx: Ctx; layout: LayoutApi; cover?: ReactNode; /** drawn in place of the panels (another box's screen); the run bar stays */ instead?: ReactNode; /** panels that are not drawn at all */ without?: string[] }) {
  usePictureFocus() // a card may be absent by the picture's view
  const placed = resolve(place, ctx.size, layout.key, layout.layout, (spec) => !without?.includes(spec.id) && !spec.absent?.({ status: ctx.status, place }))
  const shown = placed.filter((p) => !p.hidden)
  const hidden = placed.filter((p) => p.hidden)
  const floating = shown.filter((p) => p.region === 'float')
  const tools = toolbarFor(place)
  const Slot = toolbarSlotFor(place)
  // the right region beside the main area: its width is a layout setting with twins in the menu; a workspace may hide it (*Map only*)
  const beside = ctx.size !== 'phone' && !(ctx.size === 'tablet' && ctx.orientation === 'portrait')
  const range = rightRange(place, ctx.size)
  const footId = mapOnlyFoot(place)
  const mapOnly = !!footId && layout.layout.mapOnly?.[place] === true && ctx.size !== 'phone'
  const docks = useRef<HTMLDivElement>(null)
  const [dragW, setDragW] = useState<number | null>(null)
  // the column beside the main area starts hidden when the main panel could not dock what it needs (the map panel's rail, 880 px): a width rule, never a device rule
  const col = useColumnChoice(place)
  const setCol = (v: 'auto' | 'open' | 'shut') => setColumn(place, v)
  const [dockW, setDockW] = useState<number | null>(null)
  const slack = useRef<number | null>(null)
  useLayoutEffect(() => {
    const el = docks.current
    if (!el) return
    const measure = () => setDockW(Math.round(el.getBoundingClientRect().width))
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    return () => ro.disconnect()
  }, [])
  const clampW = (w: number) => Math.round(Math.min(range.max, Math.max(range.min, w)))
  const widthNow = () => docks.current?.querySelector<HTMLElement>('.ws-right')?.getBoundingClientRect().width ?? range.min
  const setWidth = (w: number) => layout.width(place, clampW(w))

  const menu = (p: Placed, stack: Stack | null): MenuItem[] => {
    const id = p.spec.id
    const change = (c: Parameters<LayoutApi['change']>[2]) => layout.change(place, id, c)
    const items: MenuItem[] = [...(p.spec.menu?.({ ...ctx, region: p.region, workspace: place === 'fleet' ? undefined : place }) ?? [])]
    if (p.region !== 'main') items.push({ id: 'main', label: t('shell.move_main'), go: () => change({ region: 'main', stack: id, collapsed: false }) })
    if (p.region !== 'right') items.push({ id: 'right', label: t('shell.move_right'), go: () => change({ region: 'right', stack: id, collapsed: false }) })
    if (p.region !== 'float') items.push({ id: 'float', label: t('shell.float'), go: () => {
      for (const f of floating.slice(0, Math.max(0, floating.length - FLOATS[ctx.size] + 1))) layout.change(place, f.spec.id, { region: 'right', stack: f.spec.id })
      change({ region: 'float', stack: id, collapsed: false })
    } })
    if (stack && stack.panels.length > 1) items.push({ id: 'unstack', label: t('shell.unstack'), go: () => change({ stack: id }) })
    else if (p.region !== 'float') for (const o of shown) if (o.region === p.region && o.spec.id !== id) {
      items.push({ id: `stack-${o.spec.id}`, label: t('shell.stack_with', { panel: t(o.spec.title) }), go: () => { change({ stack: o.stack, collapsed: false }); layout.tab(place, o.stack, id) } })
      break
    }
    if (p.region !== 'float' && !p.foldable) items.push({ id: 'fold', label: t('shell.collapse'), go: () => change({ collapsed: true }) })
    if (p.spec.canHide !== false) items.push({ id: 'hide', label: t('shell.hide'), go: () => change({ hidden: true }) })
    for (const h of hidden) items.push({ id: `show-${h.spec.id}`, label: t('shell.show', { panel: t(h.spec.title) }), go: () => layout.change(place, h.spec.id, { hidden: false, collapsed: true }) })
    // the right region's own entries (a drag's twins), on its first stack
    if (stack && stack === right[0] && !mapOnly) {
      if (beside) {
        items.push({ id: 'narrower', label: t('shell.narrower'), go: () => setWidth(widthNow() - range.step) })
        items.push({ id: 'wider', label: t('shell.wider'), go: () => setWidth(widthNow() + range.step) })
        items.push({ id: 'reset-width', label: t('shell.reset_width'), go: () => layout.width(place, undefined) })
      }
      if (footId) items.push({ id: 'map-only', label: t('shell.map_only'), go: () => layout.mapOnly(place, true) })
    }
    items.push({ id: 'reset', label: t('shell.reset_workspace'), go: () => layout.reset(place) })
    return items
  }

  const main = stacks(shown.filter((p) => p.region === 'main')), right = stacks(shown.filter((p) => p.region === 'right'))
  const frame = (s: Stack) => {
    const tab = layout.layout.tabs[`${place}/${s.id}`]
    const p = s.panels.find((x) => x.spec.id === tab) ?? s.panels[0]
    const title = t(p.spec.title)
    const c: PanelCtx = { ...ctx, region: s.region, workspace: place === 'fleet' ? undefined : place }
    return (
      <section key={`${s.region}/${s.id}`} className={`pf${p.collapsed ? ' strip' : ''}`} data-panel={p.spec.id} aria-label={title}>
        <header className="pf-head">
          {footId && s === right[0] && !mapOnly && (
            <button type="button" className="ws-maponly" data-testid="ws-map-only" aria-label={t('shell.map_only')} title={t('shell.map_only')} onClick={() => layout.mapOnly(place, true)}>
              <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><path d="M3 4h14v12H3zM12 4v12M9 8l-2 2 2 2" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" strokeLinecap="round" /></svg>
            </button>
          )}
          {footId && s === right[0] && !mapOnly && <Term id="map-only"><></></Term>}
          {s.panels.length > 1 ? (
            <div className="pf-tabs" role="tablist" data-scrolls="">
              {s.panels.map((x) => <button key={x.spec.id} type="button" role="tab" aria-selected={x === p} onClick={() => layout.tab(place, s.id, x.spec.id)}>{t(x.spec.title)}</button>)}
            </div>
          ) : (
            <><h2>{p.spec.heading?.(c) ?? title}</h2>{p.spec.header && !p.collapsed ? <div className="pf-head-tools">{p.spec.header(c)}</div> : <SummaryBadge spec={p.spec} ctx={c} />}</>
          )}
          {p.region !== 'float' && p.foldable && (
            <button type="button" className="pf-collapse" aria-expanded={!p.collapsed} data-testid={`pc-${p.spec.id}`}
              aria-label={p.collapsed ? t('shell.expand_panel', { panel: title }) : t('shell.collapse_panel', { panel: title })}
              title={p.collapsed ? t('shell.expand') : t('shell.collapse')}
              onClick={() => layout.change(place, p.spec.id, { collapsed: !p.collapsed })}>
              <Icon name={p.collapsed ? 'chevron_down' : 'chevron_up'} size={18} />
            </button>
          )}
          <PanelMenu title={title} items={menu(p, s)} />
        </header>
        {!p.collapsed && <PanelBody spec={p.spec} ctx={c} />}
      </section>
    )
  }

  const basis = Math.max(0, ...right.map((s) => s.panels[0].basis ?? 0))
  const saved = layout.layout.widths?.[place]
  const px = dragW ?? (saved !== undefined ? clampW(saved) : basis || undefined)
  const need = Math.max(0, ...main.map((s) => s.panels[0].spec.needsWidth?.(place) ?? 0))
  const hasColumn = right.length > 0 && beside && !mapOnly
  const colButton = need > 0 && hasColumn
  const el = docks.current
  const cs = el ? getComputedStyle(el) : null
  const gap = cs ? parseFloat(cs.getPropertyValue('--gap')) || 12 : 12
  const rightNow = el?.querySelector<HTMLElement>('.ws-right')?.getBoundingClientRect().width
  const mainNow = el?.querySelector<HTMLElement>('.ws-main')?.getBoundingClientRect().width
  if (rightNow && mainNow && dockW) slack.current = dockW - rightNow - mainNow
  const rightEff = rightNow || clampW(px ?? (cs ? parseFloat(cs.getPropertyValue('--right-def')) || range.min : range.min))
  const fits = dockW == null || !colButton || dockW - rightEff - (slack.current ?? 3 * gap) >= need
  const shut = colButton && (col === 'shut' || (col === 'auto' && !fits))
  const columnOn = hasColumn && !shut
  const dragStart = useRef<{ x: number; w: number } | null>(null)
  const footSpec = footId ? panelById(footId) : undefined
  const RunBar = runBarSlot()
  return (
    <div className="ws">
      {!instead && (tools.length > 0 || Slot || colButton) && (
        <div className="ws-tools" role="toolbar" aria-label={t('shell.toolbar')} data-scrolls="">
          {Slot && <Slot />}
          {tools.map((k) => <button key={k} type="button" disabled aria-describedby="ws-tools-why">{t(k)}</button>)}
          {colButton && <button type="button" className="ws-column" data-testid="ws-column" aria-pressed={!shut} title={t('shell.column_hint')} onClick={() => setCol(shut ? 'open' : 'shut')}>{t('shell.column')}</button>}
          {tools.length > 0 && <span id="ws-tools-why" className="hint-text" data-why="">{t('shell.coming_soon')}</span>}
        </div>
      )}
      {instead ? <div className="ws-docks one">{instead}</div> : <div ref={docks} className={`ws-docks${columnOn ? '' : ' one'}`} data-map-only={mapOnly ? '' : undefined} data-covered={cover ? '' : undefined}
        style={{ ['--right-min' as string]: `${range.min}px`, ['--right-max' as string]: `${range.max}px`, ...(px && beside ? { ['--right-w' as string]: `${px}px` } : {}) } as React.CSSProperties}>
        {cover}
        <div className="ws-main" data-slot="main" data-scrolls="">{main.map(frame)}{main.length + right.length === 0 && <p className="hint-text">{t('shell.dest_empty')}</p>}</div>
        {columnOn && <div className="ws-right" data-slot="right" data-scrolls="">{right.map(frame)}</div>}
        {columnOn && (
          <div className="ws-resize" role="separator" aria-orientation="vertical" tabIndex={0} aria-label={t('shell.resize_right')} data-testid="ws-resize"
            aria-valuemin={range.min} aria-valuemax={range.max} aria-valuenow={Math.round(px ?? widthNow())}
            onKeyDown={(e) => { if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') { e.preventDefault(); setWidth(widthNow() + (e.key === 'ArrowLeft' ? range.step : -range.step)) } }}
            onDoubleClick={() => layout.width(place, undefined)}
            onPointerDown={(e) => { dragStart.current = { x: e.clientX, w: widthNow() }; e.currentTarget.setPointerCapture(e.pointerId) }}
            onPointerMove={(e) => { if (dragStart.current) setDragW(clampW(dragStart.current.w + dragStart.current.x - e.clientX)) }}
            onPointerUp={() => { dragStart.current = null; if (dragW !== null) { setWidth(dragW); setDragW(null) } }} />
        )}
        {mapOnly && <button type="button" className="ws-showplan" data-testid="ws-show-plan" onClick={() => layout.mapOnly(place, false)}>{t('shell.show_plan')}</button>}
        {stacks(floating).slice(0, FLOATS[ctx.size]).map((s, i) => (
          <Float key={s.id} index={i} at={s.panels[0]} save={(x, y) => layout.change(place, s.panels[0].spec.id, { x, y })} close={() => layout.change(place, s.panels[0].spec.id, { region: 'right' })}>
            {frame(s)}
          </Float>
        ))}
        {shown.length === 0 && <div className="pf-state"><p>{t('shell.all_hidden')}</p><button type="button" onClick={() => layout.reset(place)}>{t('shell.reset_workspace')}</button></div>}
      </div>}
      {mapOnly && footSpec?.foot && (
        <div className="ws-foot" data-testid="ws-foot" data-panel-foot={footSpec.id} role="region" aria-label={t(footSpec.title)}>{footSpec.foot({ ...ctx, region: 'right', workspace: place === 'fleet' ? undefined : place })}</div>
      )}
      {RunBar && ctx.size !== 'phone' && place !== 'fleet' && <RunBar c={{ ...ctx, region: 'main', workspace: place }} />}
    </div>
  )
}

/** A floating card (ADR 0046): Close and the drag handle in a 40 px strip at its left; arrows move it, a double tap puts it back. */
function Float({ children, index, at, save, close }: { children: React.ReactNode; index: number; at: Placed; save: (x?: number, y?: number) => void; close: () => void }) {
  const ref = useRef<HTMLDivElement>(null)
  const [drag, setDrag] = useState<{ x: number; y: number } | null>(null)
  const from = useRef<{ dx: number; dy: number } | null>(null)
  const clamp = (x: number, y: number) => {
    const a = ref.current!.parentElement!.getBoundingClientRect(), c = ref.current!.getBoundingClientRect()
    return { x: Math.round(Math.min(Math.max(0, x), a.width - c.width)), y: Math.round(Math.min(Math.max(0, y), a.height - c.height)) }
  }
  const pos = drag ?? (at.x === undefined ? null : { x: at.x, y: at.y! })
  const move = (dx: number, dy: number) => {
    const c = ref.current!, p = clamp(c.offsetLeft + dx, c.offsetTop + dy)
    save(p.x, p.y)
  }
  return (
    <div className="ws-float" ref={ref} style={pos ? { left: pos.x, top: pos.y } : { left: 16 + index * 32, top: 16 + index * 32 }}>
      <div className="ws-float-strip">
        <button type="button" aria-label={t('shell.close_float')} onClick={close}>✕</button>
        <div className="ws-grip" role="button" tabIndex={0} aria-label={t('shell.move_card')}
          onDoubleClick={() => { setDrag(null); save(undefined, undefined) }}
          onKeyDown={(e) => {
            const d = e.shiftKey ? 64 : 8
            const by = e.key === 'ArrowLeft' ? [-d, 0] : e.key === 'ArrowRight' ? [d, 0] : e.key === 'ArrowUp' ? [0, -d] : e.key === 'ArrowDown' ? [0, d] : null
            if (by) { e.preventDefault(); move(by[0], by[1]) }
          }}
          onPointerDown={(e) => { const c = ref.current!; from.current = { dx: e.clientX - c.offsetLeft, dy: e.clientY - c.offsetTop }; e.currentTarget.setPointerCapture(e.pointerId) }}
          onPointerMove={(e) => { if (from.current) setDrag(clamp(e.clientX - from.current.dx, e.clientY - from.current.dy)) }}
          onPointerUp={() => { from.current = null; if (drag) { save(drag.x, drag.y); setDrag(null) } }}>⋮⋮</div>
      </div>
      {children}
    </div>
  )
}
