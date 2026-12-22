import { ReactNode, useEffect, useState } from 'react'
import { t } from '../i18n'
import type { Status } from '../api'
import { PanelBody, PanelMenu, SummaryBadge } from './PanelFrame'
import { builtPanels, panelById, runBarSlot } from './registry'
import { Workspace } from './Workspace'
import { PanelHelp, startTopic } from './PanelHelp'
import { trackHelpTopic } from './helpTopics'
import { Icon } from './icons'
import { GearIcon } from '../boxsettings/icons'
import { PHONE_DESTINATIONS, WORKSPACES, goTo, type Route } from './route'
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
  // the "?": help for the panel the person was working in (a sheet), never a jump away from the work
  const [helpAt, setHelpAt] = useState<{ topic: string | null } | null>(null)
  useEffect(() => { trackHelpTopic() }, [])
  const place = route.at === 'fleet' ? 'fleet' : ws
  const name = status?.box?.name || t('shell.this_box')
  const locked = status?.access?.mode === 'password'
  const role = locked ? t(`shell.role_${ctx.role}`) : null
  const theme = <button type="button" className="tb-btn" onClick={p.onTheme} aria-label={p.themeLabel}><Icon name="theme" /></button>
  const help = <button type="button" className="tb-btn" data-testid="panel-help-open" aria-haspopup="dialog" aria-expanded={!!helpAt} onClick={() => setHelpAt(helpAt ? null : { topic: startTopic(place, phone) })} aria-label={t('shell.help')}><Icon name="help" /></button>

  const topbar = (
    <header className="tb" data-slot="topbar">
      <img className="mark" src={p.logo} alt={t('app.mark')} width="26" height="26" />
      {!phone && <h1>Sky<span>Ctl</span></h1>}
      {/* one scope: nothing is drawn that is not built (no All scopes page, no journal bell until they do something); the list keeps Add a scope */}
      <Popover className="switcher" label={t('shell.scope', { name })} button={<span><b>{name}</b><small>{phone && role ? role : t('shell.kind_deepsky')}</small></span>}>
        <button type="button" onClick={() => p.onSettings('boxes')}>{t('shell.add_scope')}</button>
      </Popover>
      <span className="tb-space" />
      <span className={`tb-link ${connected ? 'ok' : 'bad'}`} data-testid="ds-link"><i aria-hidden="true" />{connected ? t('app.online') : t('app.reconnecting')}</span>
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
        ? PHONE_DESTINATIONS.map((d) => navItem(d, t(`shell.dest_${d}`), dest === d, () => setDest(d)))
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
          {PHONE_DESTINATIONS.map((d) => navItem(d, t(`shell.dest_${d}`), dest === d, () => setDest(d)))}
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
function PhoneScreen({ dest, ctx }: { dest: Destination; ctx: Omit<PanelCtx, 'region'> }) {
  const [more, setMore] = useState<{ id: string; ws: WorkspaceId } | null>(null)
  const c: PanelCtx = { ...ctx, region: 'main', screen: dest, workspace: more?.ws }
  const RunBar = runBarSlot()
  const bar = RunBar && dest !== 'glance' ? <div className="phone-bar" data-testid="phone-bar"><RunBar c={c} /></div> : null
  const order = (s: PanelSpec) => (s.phone.kind === 'glance' ? s.phone.order : 99)
  const on = (s: PanelSpec) => s.phone.kind === 'screen' && s.phone.destination === dest
  const card = (s: PanelSpec) => (
    <section key={s.id} className="pf card" data-panel={s.id} aria-label={t(s.title)}>
      <header className="pf-head"><h2>{t(s.title)}</h2><SummaryBadge spec={s} ctx={c} /><PanelMenu title={t(s.title)} items={[]} /></header>
      <PanelBody spec={s} ctx={c} />
    </section>
  )
  let list: PanelSpec[]
  if (dest === 'glance') list = builtPanels().filter((s) => s.phone.kind === 'glance').sort((a, b) => order(a) - order(b))
  else list = builtPanels().filter(on)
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
