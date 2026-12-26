import { t } from '../../i18n'
import { registerSection, type Ctx, type Summary } from '../registry'
import { secureAddress, type SecureInfo } from './api'
import { SecurePage } from './SecurePage'
import { onDesktop, onMac } from '../../platform'

/**
 * Settings > Secure address (ADR 0085, slice H5, ADR 0056): a trusted https name for the box. The list's line comes from `status.secure_address`
 * (every second, for everyone); it never raises the gear's dot, which is for security that needs attention and nothing else.
 */
let last: SecureInfo | null = null

/** The page tells the list what it read (nothing is needed: the status carries the line). */
export function rememberSecure(info: SecureInfo): void {
  last = info
}

function summary(c: Ctx): Summary {
  void last
  if (onDesktop(c.status)) return { text: t(onMac(c.status) ? 'macos.secure' : 'windows.secure') }
  const s = c.status?.secure_address
  if (!s || !s.enabled) return { text: t('secure.summary_off') }
  if (s.state === 'rate_limited') return { text: t('secure.summary_limited'), tone: 'warn' }
  if (s.state === 'error') return { text: t('secure.summary_trouble'), tone: 'warn' }
  if (s.state === 'issued' || (s.state === 'renewing' && s.https_port != null)) {
    const a = secureAddress(s)
    return a ? { text: a.replace(/^https:\/\//, ''), tone: s.production ? 'ok' : 'warn' } : { text: t('secure.summary_working') }
  }
  return { text: t('secure.summary_working') }
}

export function registerSecureSection(): void {
  registerSection({
    id: 'secure-address', title: () => t('secure.title'), icon: 'lock', group: 'box', order: 26, scope: 'box',
    summary,
    // nothing here disturbs a recording: it works with the network and the certificate, not the camera or the mount
    safeDuringRecording: true, danger: true, minRole: 'admin',
    keywords: ['https', 'secure', 'address', 'certificate', 'safari', 'iphone', 'ipad', 'slow', 'qr', 'name', 'skyctl.link', 'lets encrypt'],
    render: (c) => onDesktop(c.status) ? <p className="hint-text gate-why" role="note">{t(onMac(c.status) ? 'macos.secure' : 'windows.secure')}</p> : <SecurePage c={c} />,
  })
}
