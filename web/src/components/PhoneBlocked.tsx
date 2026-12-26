import { t } from '../i18n'
import type { PhoneBlockedInfo } from '../platform'
import { ToneIcon } from './ui'

/** Windows or macOS keeps phones and tablets out (the network is Public on Windows, or the firewall): said where the person is about to use one, with how to fix it. The app changes neither. */
export function PhoneBlocked({ blocked }: { blocked: PhoneBlockedInfo | null | undefined }) {
  if (!blocked) return null
  return (
    <p className="hint-text gate-why" role="note" data-testid={`phone-blocked-${blocked.reason}`}>
      <ToneIcon tone="warn" size={14} />{' '}{t(blocked.reason === 'public' ? 'windows.blocked_public' : blocked.reason === 'macos_firewall' ? 'macos.blocked_firewall' : 'windows.blocked_firewall')}
    </p>
  )
}
