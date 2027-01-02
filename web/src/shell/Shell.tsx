import { ReactNode, useEffect, useState } from 'react'
import { t } from '../i18n'
import type { Status } from '../api'
import { PanelBody, PanelMenu, SummaryBadge } from './PanelFrame'
import { allPanels, panelById, runBarSlot } from './registry'
import { Workspace } from './Workspace'
import { PanelHelp, startTopic } from './PanelHelp'
import { trackHelpTopic } from './helpTopics'
import { useMapLinks } from './mapLink'
import { Icon } from './icons'
import { NightClock } from './NightClock'
import { GearIcon } from '../boxsettings/icons'
import { DESTINATIONS, PHONE_DESTINATIONS, WORKSPACES, goTo, type Route } from './route'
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
  /** The phone's second line under the rig name while a run is on ("Running · 85 of 120"); else camera · mount. */
  runLine?: string | null
  /** A task sheet that lies over the workspace's panels (the rail, the bars and the run bar stay). Not drawn on a phone. */
  cover?: ReactNode
  /** Workspaces that have something to look at: a warn dot on their rail item. */
  attention?: string[]
  /** A mark beside a destination's name on the phone (the fleet's Beta, ADR 0093). */
  badges?: Record<string, ReactNode>
  /** With several boxes (ADR 0093): what wraps the rig name (the switcher), and the phone gets its Scopes destination. */
  rigMenu?: (rig: ReactNode) => ReactNode
  /** Drawn in place of the workspace's panels (another box's screen). */
  instead?: ReactNode
  /** Panels that are not drawn (what they act on is another page's). */
  without?: string[]
  /** Rail items that stay on another page: greyed, with where under the name. They still open, and say so. */
  off?: Partial<Record<string, string>>
  /** a badge after the name in the top bar's left side (the deep-sky screen is Beta) */
  badge?: ReactNode
  /** Chips of the top bar's right side. */
  extra?: ReactNode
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
  // Scopes is the phone's form of `#fleet`, so the address and the tab go together: a reload there (adding a scope needs one) comes back to it
  const fleet = route.at === 'fleet'
  const [dest, setDest] = useState<Destination>(fleet ? 'scopes' : 'glance')
  useEffect(() => { setDest((d) => (fleet ? 'scopes' : d === 'scopes' ? 'glance' : d)) }, [fleet])
  const pick = (d: Destination) => {
    setDest(d)
    if (d === 'scopes') goTo('#fleet')
    else if (fleet) goTo(`#/${ws}`)
  }
  const mapLinks = useMapLinks()
  useEffect(() => { if (mapLinks > 0) setDest('glance') }, [mapLinks])
  // the "?": help for the panel the person was working in (a sheet), never a jump away from the work
  const [helpAt, setHelpAt] = useState<{ topic: string | null } | null>(null)
  useEffect(() => { trackHelpTopic() }, [])
  const place = route.at === 'fleet' ? 'fleet' : ws
  // one scope has no Scopes page on a phone; several do
  const destinations = p.rigMenu ? DESTINATIONS : PHONE_DESTINATIONS
  const theme = <button type="button" className="tb-btn" onClick={p.onTheme} aria-label={p.themeLabel}><Icon name="theme" /></button>
  const help = <button type="button" className="tb-btn" data-testid="panel-help-open" aria-haspopup="dialog" aria-expanded={!!helpAt} onClick={() => setHelpAt(helpAt ? null : { topic: startTopic(place, phone) })} aria-label={t('shell.help')}><Icon name="help" /></button>

  // the rig is what is at the end of the cable: the optical setup in use, with the camera and the mount under it (status.rig)
  const rig = status?.rig
  const rigName = rig ? rig.setup || t('shell.rig_no_setup') : ''
  const devices = rig ? [rig.camera, rig.mount].filter(Boolean).join(' · ') || t('shell.rig_no_devices') : ''
  const under = phone && p.runLine ? p.runLine : devices
  // a chip only when something is not normal: the link is down, or somebody else is looking
  const watching = status?.access?.watching ?? 0
  const chip = !connected
    ? <span className="tb-chip bad" role="status" data-testid="ds-link"><Icon name="wifi" size={16} /><span>{t('shell.link_lost')}</span></span>
    : !phone && watching > 0 ? <span className="tb-chip" data-testid="ds-watching"><Icon name="eye" size={16} /><span>{t('shell.watching', { count: watching })}</span></span> : null

  const topbar = (
    <header className="tb" data-slot="topbar">
      <div className="tb-left">
        <img className="mark" src={p.logo} alt={t('app.mark')} width="26" height="26" />
        {!phone && <h1>Sky<span>Ctl</span></h1>}
        {p.badge}
        {(p.rigMenu ?? ((r: ReactNode) => r))(<div className="tb-rig" data-testid="rig" data-tour="rig"><b title={rigName}>{rigName}</b><small title={under}>{under}</small></div>)}
      </div>
      <NightClock serverMs={status?.server_time_unix_ms} connected={connected} band={!phone} />
      <div className="tb-right" data-chip={chip ? (connected ? 'quiet' : 'lost') : undefined}>
        {p.extra}
        {chip}
        {!phone && help}
        {!phone && theme}
        {phone && <Popover label={t('shell.more_menu')} button={<span aria-hidden="true">⋯</span>}>{theme}{help}</Popover>}
        <button type="button" className="tb-btn gearbtn" data-testid="settings-gear" data-tour="settings-gear" onClick={() => p.onSettings()} aria-label={t('app.settings')} aria-haspopup="dialog"><GearIcon /></button>
      </div>
    </header>
  )

  const navItem = (id: string, label: string, on: boolean, go: () => void) => (
    <button key={id} type="button" className={`nav-item${on ? ' on' : ''}${p.off?.[id] ? ' off' : ''}`} aria-current={on ? 'page' : undefined} data-testid={`ds-nav-${id}`} title={p.off?.[id] ?? label} onClick={go}><Icon name={id} /><span>{label}</span>{p.badges?.[id]}{p.off?.[id] && <small>{p.off[id]}</small>}{!on && p.attention?.includes(id) && <i className="nav-dot" data-testid={`ds-nav-dot-${id}`} aria-hidden="true" />}</button>
  )
  const nav = portrait ? null : (
    <nav className="rail" data-slot="rail" aria-label={t('shell.workspaces')} data-scrolls="">
      {phone
        ? destinations.map((d) => navItem(d, t(`shell.dest_${d}`), dest === d, () => pick(d)))
        : WORKSPACES.map((w) => navItem(w, t(`shell.ws_${w}`), route.at === 'workspace' && ws === w, () => goTo(`#/${w}`)))}
    </nav>
  )

  const area = route.at === 'kit' ? p.kit
    : phone ? <PhoneScreen dest={dest} ctx={ctx} without={p.without} />
    : <Workspace place={route.at === 'fleet' ? 'fleet' : ws} ctx={ctx} layout={p.layout} cover={p.cover} instead={p.instead} without={p.without} />

  return (
    <div className={`ds${route.at === 'fleet' ? ' fleet' : ''}`} data-testid="deepsky">
      {topbar}
      {nav}
      <main className="area" data-slot="workspace" aria-label={route.at === 'fleet' ? t('shell.all_scopes') : t(`shell.ws_${ws}`)}>{area}</main>
      {p.statusBar}
      {portrait && (
        <nav className="bottombar" data-slot="bottombar" aria-label={t('shell.workspaces')}>
          {destinations.map((d) => navItem(d, t(`shell.dest_${d}`), dest === d, () => pick(d)))}
        </nav>
      )}
      {helpAt && <PanelHelp place={place} topic={helpAt.topic} onTopic={(id) => setHelpAt({ topic: id })} onClose={() => setHelpAt(null)} onGeneral={() => { setHelpAt(null); p.onSettings('help') }} />}
      <div data-slot="overlays">{p.overlays}</div>
    </div>
  )
}

/**
 * A phone shows one screen per destination, built from the panels' phone forms (C.4): status, and the rescue actions. Under every screen but Glance (whose card has the
 * buttons) sits the compact run bar, the one place Pause, Abort and Stop motion are, at 44 px. More lists the workspaces, each with what a phone can read; what
 * needs a wide screen says so once, at the foot (K9).
 */
function PhoneScreen({ dest, ctx, without = [] }: { dest: Destination; ctx: Omit<PanelCtx, 'region'>; without?: string[] }) {
  const [more, setMore] = useState<{ id: string; ws: WorkspaceId } | null>(null)
  const c: PanelCtx = { ...ctx, region: 'main', screen: dest, workspace: more?.ws }
  const RunBar = runBarSlot()
  // no run bar under Scopes: a Stop there would not say which box it stops (ADR 0093)
  const bar = RunBar && dest !== 'glance' && dest !== 'scopes' ? <div className="phone-bar" data-testid="phone-bar"><RunBar c={c} /></div> : null
  const order = (s: PanelSpec) => (s.phone.kind === 'glance' ? s.phone.order : 99)
  const on = (s: PanelSpec) => s.phone.kind === 'screen' && s.phone.destination === dest
  const card = (s: PanelSpec) => (
    <section key={s.id} className="pf card" data-panel={s.id} aria-label={t(s.title)}>
      <header className="pf-head"><h2>{t(s.title)}</h2><SummaryBadge spec={s} ctx={c} /><PanelMenu title={t(s.title)} items={[]} /></header>
      <PanelBody spec={s} ctx={c} />
    </section>
  )
  let list: PanelSpec[]
  if (dest === 'glance') list = allPanels().filter((s) => s.phone.kind === 'glance').sort((a, b) => order(a) - order(b))
  else list = allPanels().filter(on)
  list = list.filter((s) => !without.includes(s.id))
  if (dest === 'more') {
    const open = more ? panelById(more.id) : undefined
    return (
      <>
        <div className="phone-screen" data-scrolls="" data-testid="phone-more">
          {open ? (<><button type="button" className="phone-back" onClick={() => setMore(null)}>{t('shell.back')}</button>{card(open)}</>)
            : (<>
              {(['plan', 'frame', 'sequence', 'review', 'equipment', 'logs'] as const).map((w) => {
                const items = list.filter((s) => (s.phoneIn ?? [s.workspaces[0]?.workspace]).includes(w))
                return items.length > 0 && (
                  <div key={w} className="phone-group"><h3>{t(`shell.ws_${w}`)}</h3>
                    {items.map((s) => <button key={s.id} type="button" onClick={() => setMore({ id: s.id, ws: w })}>{t(s.title)}</button>)}</div>
                )
              })}
              <p className="hint-text" data-testid="phone-edit-elsewhere">{t('shell.phone_edit_elsewhere')}</p>
            </>)}
        </div>
        {bar}
      </>
    )
  }
  return (
    <>
      <div className="phone-screen" data-scrolls="" data-testid={`phone-${dest}`}>{list.length ? list.map(card) : <p className="hint-text">{t('shell.dest_empty')}</p>}</div>
      {bar}
    </>
  )
}
