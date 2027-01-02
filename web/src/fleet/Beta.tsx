import { Badge } from '../components/Badge'
import { t } from '../i18n'

/** The word that marks the fleet (several computers on one page, ADR 0093 addendum of 2026-12-31): it works on the simulators and is being tried on real computers. */
export function BetaBadge({ className }: { className?: string }) {
  return <Badge tone="info" className={className} title={t('fleet.beta_meaning')} data-testid="beta-badge">{t('fleet.beta')}</Badge>
}
