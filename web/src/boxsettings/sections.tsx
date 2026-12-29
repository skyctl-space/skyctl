import { gb, StorageSettings } from '../components/Storage'
import { PowerSettings } from '../components/PowerSettings'
import { registerPowerOutputsSection } from './powerout/section'
import { LANGUAGES, currentLanguage, t } from '../i18n'
import { registerGroup, registerSection } from './registry'
import { BoxPage } from './BoxPage'
import { AdvancedPage, HelpPage, LanguagePage, SiteSettings } from './pages'
import { SecurityPage } from './security/SecurityPage'
import { startRemoteSection } from './remote/section'
import { registerSecureSection } from './secure/section'
import { registerWifiSection } from './wifi/section'
import { registerAlertsSection } from './alerts/section'
import { SkyPage } from '../sky/SkySettings'
import { HorizonBlock, HorizonEditor } from '../deepsky/limits/HorizonEditor'
import { horizonDrawn } from '../deepsky/limits/horizon'

/**
 * The sections of the solar UI (ADR 0056), in the order of the list. The pages are the components that More used to hold, unchanged; a
 * section only wraps one. A deep-sky UI calls `registerSection` for its own, in the same way, and may register an id of these to replace it.
 *
 * Remote access is registered by `remote/section.tsx` and shown only where the box answers `GET /api/remote` (owner's decision of 2026-12-14).
 */
export function registerSolarSections(): void {
  registerGroup({ id: 'box', title: () => t('settings.group_box'), order: 10 })
  registerGroup({ id: 'place', title: () => t('settings.group_place'), order: 20 })
  registerGroup({ id: 'help', title: () => t('settings.group_help'), order: 30 })

  registerSection({
    id: 'box', title: () => t('settings.box'), icon: 'box', group: 'box', order: 10, scope: 'box',
    summary: (c) => ({ text: t('settings.box_summary', { name: c.status?.box?.name ?? '', mode: t(c.status?.box?.mode === 'deepsky' ? 'setup.mode_deepsky' : 'settings.mode_solar') }) }),
    safeDuringRecording: 'partly', keywords: ['name', 'mode', 'version'],
    render: (c) => <BoxPage c={c} />,
  })
  registerSection({
    id: 'security', title: () => t('settings.security'), icon: 'lock', group: 'box', order: 20, scope: 'box',
    // the gear's one dot (ADR 0056) is this section's: a box with no password needs attention, nothing else does
    summary: (c) => (c.status?.access?.mode === 'open' ? { text: t('access.summary_open'), tone: 'warn', tag: t('settings.tag_set_it') } : c.status?.access?.mode === 'password' ? { text: t('access.summary_password') } : { text: t('settings.security_summary') }),
    attention: (c) => c.status?.access?.mode === 'open' && c.status.access.reminder !== false,
    safeDuringRecording: true, danger: true, keywords: ['password', 'pin', 'devices', 'tokens', 'sign in', 'pair', 'qr', 'phone', 'audit'],
    render: (c, nav) => <SecurityPage c={c} nav={nav} />,
  })
  startRemoteSection()
  registerSecureSection()
  registerWifiSection()
  registerAlertsSection()
  registerSection({
    id: 'language', title: () => t('moretab.language'), icon: 'globe', group: 'box', order: 30, scope: 'device',
    summary: () => ({ text: LANGUAGES.find((l) => l.id === currentLanguage())?.name ?? t('moretab.english') }),
    safeDuringRecording: true, keywords: ['language', 'english', 'espanol', 'francais', 'idioma', 'langue'],
    render: () => <LanguagePage />,
  })

  registerSection({
    id: 'site', title: () => t('moretab.site_and_clock'), icon: 'pin', group: 'place', order: 10, scope: 'box',
    summary: (c) => {
      const s = c.status?.site
      const ntp = c.status?.clock?.ntp_synchronized
      if (!s) return { text: t('moretab.not_set'), tone: 'warn', tag: t('settings.tag_set_it') }
      return { text: `${s.latitude.toFixed(2)}°, ${s.longitude.toFixed(2)}°${horizonDrawn() ? ` · ${t('limits.summary_drawn')}` : ''}`, tone: ntp === false ? 'warn' : undefined }
    },
    safeDuringRecording: 'partly', keywords: ['latitude', 'longitude', 'place', 'clock', 'time'],
    // the horizon is drawn here (approved 2026-12-23): the section, or its task with the whole dialog
    wide: (task) => task === 'horizon',
    render: (c, nav) => nav.task === 'horizon'
      ? <HorizonEditor status={c.status} done={() => nav.go()} />
      : <><SiteSettings status={c.status} /><HorizonBlock phone={window.matchMedia('(max-width: 699px), (max-height: 520px) and (max-width: 950px)').matches} edit={() => nav.go('horizon')} /></>,
  })
  registerSection({
    id: 'sky', title: () => t('settings.sky'), icon: 'sky', group: 'place', order: 15, scope: 'box',
    summary: () => ({ text: t('settings.sky_summary') }),
    safeDuringRecording: true, keywords: ['sky', 'stars', 'map', 'credits', 'licence', 'license', 'pictures', 'data'],
    render: (c) => <SkyPage c={c} />,
  })
  registerSection({
    id: 'storage', title: () => t('moretab.storage'), icon: 'drive', group: 'place', order: 20, scope: 'box',
    summary: (c) => {
      const cur = c.storage?.current
      if (!cur) return { text: '' }
      const bad = !!cur.problem || cur.max_file_bytes != null || !cur.available
      return { text: t('moretab.free_free_problem', { free: gb(cur.free), problem: cur.problem || cur.max_file_bytes != null ? t('moretab.check') : '' }), tone: bad ? 'warn' : undefined }
    },
    safeDuringRecording: 'partly', keywords: ['drive', 'folder', 'eject', 'usb', 'disk', 'free space'],
    // the deep-sky screen counts frames, and its file manager opens from here (its Review is not one)
    render: (c) => c.mode === 'deepsky'
      ? <><p><button type="button" data-testid="storage-manage-files" onClick={() => c.openFiles()}>{t('deepsky.review.manage')}</button></p><StorageSettings status={c.status} deepSky openFiles={c.openFiles} /></>
      : <StorageSettings status={c.status} openFiles={c.openFiles} />,
  })
  registerPowerOutputsSection()
  registerSection({
    id: 'power', title: () => t('moretab.power_and_computer'), icon: 'power', group: 'place', order: 30, scope: 'box',
    // absent, not greyed, where the machine has nothing to show (a Pi 4 has no battery): the one exception of ADR 0021 that More already had
    when: (c) => { const pw = c.status?.power; return pw && (pw.battery || pw.pi || pw.can_sleep || pw.has_lid) ? 'show' : 'hide' },
    summary: (c) => {
      const pw = c.status?.power
      if (!pw) return { text: '' }
      const text = pw.battery ? t('moretab.battery_percent_charging', { percent: Math.round(pw.battery.percent), charging: pw.battery.charging || pw.battery.on_ac ? t('moretab.mains') : '' }) : pw.pi?.undervoltage_now ? 'under-voltage' : pw.pi?.input_v != null ? t('settings.power_supply_v', { volts: pw.pi.input_v.toFixed(2) }) : pw.awake_held ? t('moretab.keeping_awake') : ''
      return { text, tone: pw.pi?.undervoltage_now ? 'warn' : undefined }
    },
    safeDuringRecording: 'partly', keywords: ['battery', 'supply', 'sleep', 'awake', 'lid', 'voltage'],
    render: (c) => <PowerSettings status={c.status} />,
  })
  registerSection({
    id: 'advanced', title: () => t('moretab.advanced'), icon: 'sliders', group: 'place', order: 40, scope: 'box',
    summary: (c) => ({ text: `RAM buffer ${c.status?.capture ? t('moretab.buffer_mb_mb', { buffer_mb: c.status.capture.buffer_mb }) : 'automatic'} · ${c.status?.startup.enabled ?? true ? t('moretab.reconnects_at_startup') : t('moretab.manual_startup')}` }),
    safeDuringRecording: 'partly', keywords: ['buffer', 'ram', 'startup', 'memory'],
    render: (c) => <AdvancedPage status={c.status} />,
  })

  registerSection({
    id: 'help', title: () => t('moretab.help_and_records'), icon: 'help', group: 'help', order: 10, scope: 'box',
    summary: (c) => ({ text: t('moretab.enabled_tags_in_the_names', { enabled: c.status?.session_log?.enabled ? t('moretab.log_recording') : t('moretab.log_off') }) }),
    safeDuringRecording: true, keywords: ['diagnostics', 'log', 'folder names', 'tags', 'version', 'about', 'acknowledgements', 'auto-lock', 'home screen'],
    render: (c) => <HelpPage c={c} />,
  })
}
