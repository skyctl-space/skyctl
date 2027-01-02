// The status bar while the page works on another computer (ADR 0093): who serves the page, or, when that computer has alerts, the worst of them
// named (*on dome-nuc: the drive is 92 % full*) with the tone its own page gives it. They come from its glance, which the page already reads.
import { t, tr } from '../i18n'
import { useFleet } from './store'
import { managed } from './managed'
import { idOf } from './nights'

const RANK: Record<string, number> = { error: 2, warning: 1 }

export function ManagedBar({ why }: { why: string | null }) {
  const box = useFleet(true).find((b) => idOf(b) === managed?.box_id)
  if (!managed) return null
  const alerts = [...(box?.glance?.alerts ?? [])].sort((a, b) => (RANK[b.level] ?? 0) - (RANK[a.level] ?? 0))
  const top = !why ? alerts[0] : undefined
  const tone = top ? (top.level === 'error' ? 'bad' : top.level === 'warning' ? 'warn' : '') : ''
  const text = top ? t('fleet.alert_on', { name: managed.name, text: tr(top.key, top.params, top.text) }) : null
  return (
    <div className={`sbar${tone ? ` ${tone}` : ''}`} role="status" data-testid="fleet-statusbar" data-tone={tone || undefined}>
      <span className="sbar-btn">
        {text
          ? <span data-testid="fleet-alert-on" title={alerts.map((a) => tr(a.key, a.params, a.text)).join('\n')}>{text}</span>
          : <span className="sbar-idle" data-testid="fleet-served">{why ?? t('fleet.served_by', { name: managed.name })}</span>}
        {text && alerts.length > 1 && <span className="sbar-idle" data-testid="fleet-alert-more">{t('fleet.alerts_more', { count: alerts.length - 1 })}</span>}
      </span>
    </div>
  )
}
