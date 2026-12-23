import { grewOf } from './limits/grew'
import { useEffect, useRef, useState } from 'react'
import { useStatus } from '../api'
import { useSetting } from '../settings'
import { applyTheme, nextTheme, type Theme } from '../theme'
import { useStorage } from '../components/Storage'
import { useSaved } from '../saved'
import { StatusBar } from '../components/StatusBar'
import { SettingsShell } from '../boxsettings/SettingsShell'
import { closeSettings, openSettings } from '../boxsettings/route'
import { AccessLayer } from '../access/AccessLayer'
import { useSkyRoute } from '../sky/route'
import { noteMapLink } from '../shell/mapLink'
import { setSelection } from '../shell/selection'
import { FileManagerScreen } from '../components/FileManager'
import { CalSignal } from '../components/CalSignal'
import { DarksFlatsSheet } from '../components/DarksFlats'
import { useLanguage, t } from '../i18n'
import { Shell } from '../shell/Shell'
import { Kit } from '../shell/Kit'
import { loadDeviceSettings, useDeviceSetting } from '../shell/device'
import { LAYOUT_KEY, useLayout } from '../shell/layout'
import { goTo, parseRoute, useHash, type Route } from '../shell/route'
import { useRegistry } from '../shell/registry'
import { useScreen } from '../shell/sizeClass'
import type { PanelCtx, WorkspaceId } from '../shell/types'
import { useFollowBoxMode } from '../entry'
import { Wizard } from '../setup/Wizard'
import { useWizardOpen } from '../setup/state'
import { layerSettingKey } from '../sky/views'
import { registerDeepSkyPanels } from './panels'
import { registerFleet } from '../fleet/register'
import { RigSwitcher } from '../fleet/Switcher'
import { setScopeName } from '../fleet/scopeName'
import { startPlans } from './plan/api'
import { useSingleExposures } from './singleExposures'
import { activeRun } from './plan/run'
import { useNightStatus } from './NightStatus'
import { runBarState } from './runbar/state'
import { GLOVES_KEY, registerDeepSkySettings } from './settings'
import './deepsky.css'
import { GuidingAssistant } from './guiding/Assistant'
import { useAssistantOpen } from './guiding/assistantStore'


registerDeepSkyPanels()
registerDeepSkySettings()
const loaded = loadDeviceSettings([LAYOUT_KEY, GLOVES_KEY, 'workspace', layerSettingKey('plan'), 'targets.view'])

export function DeepSkyApp() {
  useLanguage()
  useRegistry()
  const [ready, setReady] = useState(false)
  useEffect(() => { void loaded.then(() => setReady(true)) }, [])
  // the plans (and the one-time migration of the old device setting to Plan 1) load with the app, not with a panel
  useEffect(() => { startPlans() }, [])
  const { status, connected } = useStatus()
  const { data: storage } = useStorage()
  useSingleExposures(status)
  const night = useNightStatus(status, storage?.current ?? null)
  const [saved] = useSaved(status)
  const [filesOpen, setFilesOpen] = useState(false)
  const [calOpen, setCalOpen] = useState(false)
  const [theme, setTheme] = useSetting<Theme>('ui.theme', 'night')
  useEffect(() => { applyTheme(theme) }, [theme])
  const [gloves] = useDeviceSetting(GLOVES_KEY, false)
  const screen = useScreen(gloves)
  const layout = useLayout(screen.size, screen.orientation)
  const [lastWs, setLastWs] = useDeviceSetting<WorkspaceId>('workspace', 'monitor')
  // the Sky sheet is not part of deep sky (ADR 0084): an old link `#sky[/id]` lands in Targets with the object selected
  const sky = useSkyRoute()
  useEffect(() => {
    if (!sky.open) return
    // a phone has no map (status and rescue only): the link lands on the status, which says where the map is
    const phone = screen.size === 'phone'
    if (phone) noteMapLink()
    else if (sky.id) setSelection('plan', sky.id)
    window.history.replaceState(null, '', window.location.pathname + window.location.search + (phone ? '' : '#/plan'))
    window.dispatchEvent(new HashChangeEvent('hashchange'))
  }, [sky.open, sky.id]) // eslint-disable-line react-hooks/exhaustive-deps
  // Settings is an overlay: the route underneath stays
  const route = parseRoute(useHash())
  const last = useRef<Route | null>(null)
  if (route) last.current = route
  const at: Route = route ?? last.current ?? { at: 'workspace', ws: lastWs }
  const ws = at.at === 'workspace' ? at.ws : lastWs
  const atWs = at.at === 'workspace' ? at.ws : null
  useEffect(() => { if (ready && atWs && atWs !== lastWs) setLastWs(atWs) }, [ready, atWs, lastWs, setLastWs])
  const wizardOpen = useWizardOpen(status)
  const assistantOpen = useAssistantOpen()
  const fleet = !!status?.fleet
  useEffect(() => { if (fleet) registerFleet() }, [fleet])
  setScopeName(fleet ? status?.rig?.setup || status?.box?.name || null : null)
  useFollowBoxMode(status, wizardOpen)
  if (!ready) return null

  const ctx: Omit<PanelCtx, 'region'> = {
    status, size: screen.size, orientation: screen.orientation, density: screen.density, phone: screen.size === 'phone',
    // the box decides what a request may do; the roles of added boxes arrive with pairing
    role: 'controller', link: { state: connected ? 'live' : 'lost' },
  }
  const openFiles = () => { closeSettings(); setFilesOpen(true) }
  const fp = status?.filter_plan?.phase === 'running' && activeRun(status) ? status.filter_plan : null
  const runLine = fp ? t('shell.run_frames', { state: t(`runbar.state_${runBarState(status, null)}`).toLocaleUpperCase(), done: String(fp.frames_done), total: String(fp.frames_total) }) : null
  return (
    <Shell
      runLine={runLine}
      cover={status && assistantOpen && atWs === 'monitor' ? <GuidingAssistant status={status} /> : null}
      rigMenu={fleet ? (rig) => <RigSwitcher>{rig}</RigSwitcher> : undefined}
      status={status} connected={connected} ctx={ctx} layout={layout} route={at} ws={ws}
      logo={theme === 'red' ? '/logo-mark-red.svg' : '/logo-mark.svg'}
      themeLabel={theme === 'day' ? t('app.switch_to_the_night_theme') : theme === 'night' ? t('app.switch_to_the_red_theme') : t('app.switch_to_the_daylight_theme')}
      onTheme={() => setTheme(nextTheme(theme))}
      onSettings={(id) => openSettings(id)}
      attention={status?.plan_run?.hfr_rise && !grewOf(status)?.silenced ? ['monitor'] : []}
      kit={<Kit ctx={ctx} panel={at.at === 'kit' ? at.panel : null} />}
      statusBar={<StatusBar status={status} connected={connected} storage={storage?.current ?? null} saved={saved} onRecordTab={false} deepsky night={night}
        onAction={(a) => { if (a.go === 'files') openFiles(); else if (a.go === 'calibration') setCalOpen(true); else if (a.go === 'security' || a.go === 'storage') openSettings(a.go); else if (a.go === 'secure') openSettings('secure-address'); else if (a.go === 'monitor') goTo('#/monitor'); else openSettings('box') }} />}
      overlays={<>
        <AccessLayer status={status} />
        <CalSignal status={status} />
        <Wizard status={status} onTour={() => { /* the guided tour is the solar screen's */ }} onCamera={() => goTo('#/equipment')} />
        <SettingsShell mode="deepsky" status={status} storage={storage} openFiles={openFiles} />
        {filesOpen && <FileManagerScreen status={status} onClose={() => setFilesOpen(false)} />}
        {calOpen && <DarksFlatsSheet status={status} onClose={() => setCalOpen(false)} />}
      </>}
    />
  )
}
