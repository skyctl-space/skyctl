import { api, reportError } from '../api'
import { t, tr } from '../i18n'
import type { PanelCtx, PanelSpec } from '../shell/types'
import { serverTime } from '../timeofday'

/** The notices waiting on the box, newest first (the status bar's own list): the phone's Alerts has no status bar to open, so they are listed here. */
function Alerts({ c }: { c: PanelCtx }) {
  const waiting = (c.status?.notices ?? []).filter((n) => !n.acked).reverse()
  if (!waiting.length) return <p className="hint-text" data-testid="alerts-none">{t('deepsky.alerts.none')}</p>
  return (
    <ul className="ps-problems" data-testid="alerts-list">
      {waiting.map((n) => (
        <li key={n.id}>
          <span>{serverTime(n.at)} · {tr(n.key, n.params, n.text)}</span>{' '}
          <button type="button" onClick={() => void api('POST', '/notices/ack', { id: n.id }).catch((e) => reportError(e, t('statusbar.dismissing_the_message')))}>{t('deepsky.alerts.dismiss')}</button>
        </li>
      ))}
    </ul>
  )
}

export const alerts: Partial<PanelSpec> = { data: { status: ['notices'] }, render: (c) => <Alerts c={c} /> }
