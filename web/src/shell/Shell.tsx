import { ReactNode, useState } from 'react'
import { t } from '../i18n'
import type { Status } from '../api'
import { PanelBody, PanelMenu, summaryOf } from './PanelFrame'
import { builtPanels, panelById } from './registry'
import { Workspace } from './Workspace'
import { Icon } from './icons'
import { GearIcon } from '../boxsettings/icons'
import { DESTINATIONS, WORKSPACES, goTo, type Route } from './route'
import type { LayoutApi } from './layout'
import type { Destination, PanelCtx, PanelSpec, WorkspaceId } from './types'
import './shell.css'

export interface ShellProps {
  status: Status | null
  connected: boolean
  ctx: Omit<PanelCtx, 'region'>
  layout: LayoutApi
  route: Route
  ws: WorkspaceId
  logo: string
  themeLabel: string
  onTheme: () => void
  onSettings: (id?: string) => void
  statusBar: ReactNode
  overlays: ReactNode
  kit: ReactNode
}

function Popover({ label, button, children, className = '' }: { label: string; button: ReactNode; children: ReactNode; className?: string }) {
  const [open, setOpen] = useState(false)
  return (
    <div className={`tb-pop ${className}`} onKeyDown={(e) => { if (e.key === 'Escape') setOpen(false) }} onBlur={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node)) setOpen(false) }}>
      <button type="button" className="tb-btn" aria-label={label} aria-expanded={open} onClick={() => setOpen(!open)}>{button}</button>
      {open && <div className="tb-sheet" onClick={() => setOpen(false)}>{children}</div>}
    </div>
  )
}

/** The shell (B.1): top bar, rail or bottom bar, workspace area, status bar, overlay root. It names no panel: what is in each comes from the registry. */
export function Shell(p: ShellProps) {
  const { status, connected, ctx, route, ws } = p
  const phone = ctx.size === 'phone'
  const portrait = phone && ctx.orientation === 'portrait'
  const [dest, setDest] = useState<Destination>('glance')
  const name = status?.box?.name || t('shell.this_box')
  const locked = status?.access?.mode === 'password'
  const role = locked ? t(`shell.role_${ctx.role}`) : null
  const theme = <button type="button" className="tb-btn" onClick={p.onTheme} aria-label={p.themeLabel}><Icon name="theme" /></button>
  const help = <button type="button" className="tb-btn" onClick={() => p.onSettings('help')} aria-label={t('shell.help')}><Icon name="help" /></button>

  const topbar = (
    <header className="tb" data-slot="topbar">
      <img className="mark" src={p.logo} alt={t('app.mark')} width="26" height="26" />
      {!phone && <h1>{t('app.sky')}<span>{t('app.ctl')}</span></h1>}
      {/* one scope: its name and no chevron; the fleet and Add a scope are reached from the list it opens */}
      <Popover className="switcher" label={t('shell.scope', { name })} button={<span><b>{name}</b><small>{phone && role ? role : t('shell.kind_deepsky')}</small></span>}>
        <button type="button" onClick={() => (portrait ? setDest('scopes') : goTo('#fleet'))}>{t('shell.all_scopes')}</button>
        <button type="button" onClick={() => p.onSettings('boxes')}>{t('shell.add_scope')}</button>
      </Popover>
      <span className="tb-space" />
      <span className={`tb-link ${connected ? 'ok' : 'bad'}`} data-testid="ds-link"><i aria-hidden="true" />{connected ? t('app.online') : t('app.reconnecting')}</span>
      <Popover label={t('shell.journal')} button={<Icon name="bell" />}><p className="hint-text">{t('shell.journal_soon')}</p></Popover>
      {!phone && role && <span className="tb-role">{role}</span>}
      {!phone && theme}
      {!phone && help}
      <button type="button" className="tb-btn gearbtn" data-testid="settings-gear" onClick={() => p.onSettings()} aria-label={t('app.settings')} aria-haspopup="dialog"><GearIcon /></button>
      {phone && <Popover label={t('shell.more_menu')} button={<span aria-hidden="true">⋯</span>}>{theme}{help}</Popover>}
    </header>
  )

  const navItem = (id: string, label: string, on: boolean, go: () => void) => (
    <button key={id} type="button" className={`nav-item${on ? ' on' : ''}`} aria-current={on ? 'page' : undefined} data-testid={`ds-nav-${id}`} title={label} onClick={go}><Icon name={id} /><span>{label}</span></button>
  )
  const nav = portrait ? null : (
    <nav className="rail" data-slot="rail" aria-label={t('shell.workspaces')} data-scrolls="">
      {phone
        ? DESTINATIONS.map((d) => navItem(d, t(`shell.dest_${d}`), dest === d, () => setDest(d)))
        : WORKSPACES.map((w) => navItem(w, t(`shell.ws_${w}`), route.at === 'workspace' && ws === w, () => goTo(`#/${w}`)))}
    </nav>
  )

  const area = route.at === 'kit' ? p.kit
    : phone ? <PhoneScreen dest={dest} ctx={ctx} />
    : <Workspace place={route.at === 'fleet' ? 'fleet' : ws} ctx={ctx} layout={p.layout} />

  return (
    <div className={`ds${route.at === 'fleet' ? ' fleet' : ''}`} data-testid="deepsky">
      {topbar}
      {nav}
      <main className="area" data-slot="workspace" aria-label={route.at === 'fleet' ? t('shell.all_scopes') : t(`shell.ws_${ws}`)}>{area}</main>
      {p.statusBar}
      {portrait && (
        <nav className="bottombar" data-slot="bottombar" aria-label={t('shell.workspaces')}>
          {DESTINATIONS.map((d) => navItem(d, t(`shell.dest_${d}`), dest === d, () => setDest(d)))}
        </nav>
      )}
      <div data-slot="overlays">{p.overlays}</div>
    </div>
  )
}

/** A phone shows one screen per destination, built from the panels' phone forms (C.4): status, and the rescue actions. */
function PhoneScreen({ dest, ctx }: { dest: Destination; ctx: Omit<PanelCtx, 'region'> }) {
  const [more, setMore] = useState<{ id: string; ws: WorkspaceId } | null>(null)
  const c: PanelCtx = { ...ctx, region: 'main', screen: dest, workspace: more?.ws }
  const order = (s: PanelSpec) => (s.phone.kind === 'glance' ? s.phone.order : 99)
  const on = (s: PanelSpec) => s.phone.kind === 'screen' && s.phone.destination === dest
  const card = (s: PanelSpec) => (
    <section key={s.id} className="pf card" data-panel={s.id} aria-label={t(s.title)}>
      <header className="pf-head"><h2>{t(s.title)}</h2><span className="pf-sum">{summaryOf(s, c)}</span><PanelMenu title={t(s.title)} items={[]} /></header>
      <PanelBody spec={s} ctx={c} />
    </section>
  )
  let list: PanelSpec[]
  if (dest === 'glance') list = builtPanels().filter((s) => s.phone.kind === 'glance').sort((a, b) => order(a) - order(b))
  // the Run screen is the Run state's own card with all its rescue actions
  else if (dest === 'run') list = builtPanels().filter((s) => on(s) || s.phone.kind === 'glance' && s.phone.order === 1)
  else list = builtPanels().filter(on)
  if (dest === 'more') {
    const open = more ? panelById(more.id) : undefined
    return (
      <div className="phone-screen" data-scrolls="" data-testid="phone-more">
        {open ? (<><button type="button" className="phone-back" onClick={() => setMore(null)}>{t('shell.back')}</button>{card(open)}</>)
          : (['plan', 'frame', 'sequence', 'review', 'equipment', 'logs'] as const).map((w) => {
            const items = list.filter((s) => (s.phoneIn ?? [s.workspaces[0]?.workspace]).includes(w))
            return items.length > 0 && (
              <div key={w} className="phone-group"><h3>{t(`shell.ws_${w}`)}</h3>
                {items.map((s) => <button key={s.id} type="button" onClick={() => setMore({ id: s.id, ws: w })}>{t(s.title)}</button>)}</div>
            )
          })}
      </div>
    )
  }
  return <div className="phone-screen" data-scrolls="" data-testid={`phone-${dest}`}>{list.length ? list.map(card) : <p className="hint-text">{t('shell.dest_empty')}</p>}</div>
}
