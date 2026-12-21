import { t } from '../../i18n'
import { registerSection, type Ctx, type Summary } from '../registry'
import type { WifiInfo } from './api'
import { WifiPage } from './WifiPage'

/**
 * Settings > Wi-Fi (ADR 0081, ADR 0056): the network the box joins, its hotspot and the confirm window. Always listed: where the box has no helper
 * (a Mac, a computer installed without the package) the page opens and says "not available here" with the reason, rather than the section vanishing.
 * The list's line comes from `status.wifi` (every second); what the page last read (`GET /api/wifi`) only adds whether a country is set.
 */
let last: WifiInfo | null = null

/** The page tells the list what it read. */
export function rememberWifi(info: WifiInfo): void {
  last = info
}

function summary(c: Ctx): Summary {
  const w = c.status?.wifi
  if (!w) return { text: t('wifi.summary_unavailable') }
  if (w.trial) return { text: t('wifi.summary_trial'), tone: 'warn', tag: t('wifi.tag_keep') }
  if (w.hotspot) return { text: w.hotspot.rescue ? t('wifi.summary_rescue') : t('wifi.summary_hotspot_on', { ssid: w.hotspot_ssid ?? '' }) }
  if (w.mode === 'off') return { text: t('wifi.summary_off') }
  if (w.ssid) return { text: t('wifi.summary_network', { ssid: w.ssid }) }
  void last
  return { text: t('wifi.summary_no_network') }
}

export function registerWifiSection(): void {
  registerSection({
    id: 'wifi', title: () => t('wifi.title'), icon: 'remote', group: 'box', order: 24, scope: 'box',
    summary,
    // the page greys every change while a recording runs (a network change could cut the page's own path); Keep, Go back, Turn off and Extend stay
    safeDuringRecording: 'partly', danger: true, minRole: 'admin',
    keywords: ['wifi', 'wi-fi', 'hotspot', 'network', 'router', 'password', 'country', 'access point', 'ad-hoc', 'iphone', 'personal hotspot', 'address'],
    render: (c) => <WifiPage c={c} />,
  })
}
