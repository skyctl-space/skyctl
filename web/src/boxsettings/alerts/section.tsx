import { t } from '../../i18n'
import { registerSection, type Ctx, type Summary } from '../registry'
import type { NotifyInfo } from './api'
import { AlertsPage } from './AlertsPage'

/**
 * Settings > Alerts (docs/project/deep-sky/notifications.md): a push alert to the owner's phone when a run needs them, through ntfy. Admin only (the topic is
 * the secret). The list's line is what the page last read, since the status does not carry it; before the page was opened it only says what the section is.
 */
let last: NotifyInfo | null = null

/** The page tells the list what it read. */
export function rememberAlerts(info: NotifyInfo): void {
  last = info
}

function summary(c: Ctx): Summary {
  void c
  if (!last) return { text: t('alerts.summary_unknown') }
  return last.enabled ? { text: t('alerts.summary_on') } : { text: t('alerts.summary_off') }
}

export function registerAlertsSection(): void {
  registerSection({
    id: 'alerts', title: () => t('alerts.title'), icon: 'sliders', group: 'box', order: 26, scope: 'box',
    summary,
    // sending a test and switching alerts on or off disturb nothing, so the page stays usable during a recording
    safeDuringRecording: true, minRole: 'admin',
    keywords: ['alerts', 'notifications', 'ntfy', 'phone', 'push', 'needs you', 'topic', 'message'],
    render: (c) => <AlertsPage c={c} />,
  })
}
