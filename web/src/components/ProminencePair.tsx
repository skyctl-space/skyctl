import { useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, Field, useAction } from './ui'
import { useSetting } from '../settings'
import { profileOf, why } from '../profile'
import { Why } from './Profile'
import { t } from '../i18n'

/** Disc frame plus a much longer exposure for prominences, and their composite (the disc comes from the short frame). */
export function ProminencePair({ status }: { status: Status | null }) {
  const [factor, setFactor] = useSetting('capture.prom_factor', '8')
  const { err, busy, run } = useAction()
  const [ok, setOk] = useState(false)
  const idle = status?.capture.state === 'idle'
  const off = why(profileOf(status), 'prominence')
  return (
    <div>
      <p className="hint-text">{t('prominencepair.takes_the_disc_at_the')}</p>
      <Field label={t('prominencepair.longer_exposure_times')}>{(id) => <input id={id} inputMode="decimal" value={factor} onChange={(e) => setFactor(e.target.value)} />}</Field>
      <button type="button" className="wide" disabled={busy || !idle || !status?.sun || !!off} aria-describedby={off ? 'why-pair' : undefined} onClick={() => run(async () => { await api('POST', '/capture/prominence', { factor: parseFloat(factor) || 8 }); setOk(true) })}>{t('prominencepair.capture_prominence_pair')}</button>
      <Why id="why-pair" text={off} subject={t('prominencepair.prominence_pair')} />
      {ok && idle && <div className="hint-text" role="status">{t('prominencepair.saved_see_captures')}</div>}
      <ErrorLine error={err} />
    </div>
  )
}
