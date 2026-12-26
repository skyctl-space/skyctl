import { t } from '../../i18n'
import { registerSection, type Ctx, type Summary } from '../registry'
import { getRemote, type RemoteInfo } from './api'
import { RemotePage } from './RemotePage'
import { onDesktop, onMac } from '../../platform'

/**
 * Settings > Remote access (ADR 0056, ADR 0069): registered so that it EXISTS only where it works. The section is hidden until the box has
 * answered `GET /api/remote` once (a server without the route answers 404 or 405 and the section stays absent; a device that is not an Admin gets
 * 401 or 403, which still says the route exists, and the page then tells it that only an Admin may use it). What the page last read is kept here so
 * that the list can say in one line where remote access stands.
 */
let capable: 'unknown' | 'yes' | 'no' = 'unknown'
let last: RemoteInfo | null = null

/** The page tells the list what it read (the list's line follows). */
export function rememberRemote(info: RemoteInfo): void {
  if (JSON.stringify(info.tailscale) === JSON.stringify(last?.tailscale) && info.password_set === last?.password_set) { last = info; return }
  last = info
  registerRemoteSection()
}

/** One look at the route, now and when someone signs in (an Admin's sign-in is what lets the box answer). */
export function probeRemote(): void {
  void getRemote().then(({ status, info }) => {
    const next = status === 404 || status === 405 ? 'no' : info || status === 401 || status === 403 ? 'yes' : 'unknown'
    if (info) last = info
    if (next !== capable) { capable = next; registerRemoteSection() }
  }).catch(() => {})
}

function summary(c: Ctx): Summary {
  if (onDesktop(c.status)) return { text: t(onMac(c.status) ? 'macos.remote' : 'windows.remote') }
  if (!last) return { text: t('remote.summary_unknown') }
  if (!last.password_set) return { text: t('remote.summary_needs_password') }
  const ts = last.tailscale
  switch (ts.state) {
    case 'not_installed': return { text: t('remote.summary_not_installed') }
    case 'needs_login': case 'needs_machine_auth': case 'stopped': case 'starting': case 'no_state': return { text: t('remote.summary_signed_out') }
    case 'running': return ts.serving ? { text: t('remote.summary_serving', { name: ts.dns_name ?? '' }), tone: ts.funnel ? 'warn' : 'ok' } : { text: t('remote.summary_connected') }
    default: return { text: t('remote.summary_trouble'), tone: 'warn' }
  }
}

export function registerRemoteSection(): void {
  registerSection({
    id: 'remote', title: () => t('remote.title'), icon: 'remote', group: 'box', order: 25, scope: 'box',
    // absent, not greyed, on a server without the route (an older build): the section would only promise what the box cannot do
    when: () => (capable === 'yes' ? 'show' : 'hide'),
    summary,
    // the page greys Install and Sign in while a recording runs (the box refuses them); the rest works
    safeDuringRecording: 'partly', danger: true, keywords: ['tailscale', 'tailnet', 'remote', 'away', 'internet', 'https', 'share', 'friend', 'vpn', 'qr'],
    render: (c, nav) => onDesktop(c.status) ? <p className="hint-text gate-why" role="note">{t(onMac(c.status) ? 'macos.remote' : 'windows.remote')}</p> : <RemotePage c={c} nav={nav} />,
  })
}

/** Called once at the start with the other sections, and again on a sign-in. */
export function startRemoteSection(): void {
  registerRemoteSection()
  probeRemote()
  if (typeof window !== 'undefined') window.addEventListener('skyctl:signed-in', probeRemote)
}
