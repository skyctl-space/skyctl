import { useEffect, useId, useState } from 'react'
import { api, type Status } from '../../api'
import { ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { goTo } from '../../shell/route'
import type { SkyObject } from '../../sky/skyApi'
import { whyNot } from './LiveStack'
import { span } from './store'
import { useStackView } from './liveStackView'

const LENGTHS = [2, 5, 10, 20, 30, 60]
/** The server's own limit (`TARGET_TOLERANCE_DEG`): it decides; this only says so before the button is pressed. */
const TOLERANCE_DEG = 1.5

function separationDeg(ra1h: number, d1: number, ra2h: number, d2: number): number {
  const r = Math.PI / 180
  const [a1, a2, b1, b2] = [ra1h * 15 * r, ra2h * 15 * r, d1 * r, d2 * r]
  const dra = a2 - a1
  const y = Math.hypot(Math.cos(b2) * Math.sin(dra), Math.cos(b1) * Math.sin(b2) - Math.sin(b1) * Math.cos(b2) * Math.cos(dra))
  return (Math.atan2(y, Math.sin(b1) * Math.sin(b2) + Math.cos(b1) * Math.cos(b2) * Math.cos(dra)) * 180) / Math.PI
}

/**
 * *Live stack...* on the map's object card (deep sky only). It STARTS the live stack of what the mount points at now and names it after the object; it
 * never moves the mount: *Go to* is the card's own, separate, guarded button (ADR 0070). It asks once in place (the frame length), is greyed with its
 * reason when the mount points elsewhere, a stack runs or a recording does, and a phone only reads.
 */
export function LiveStackFromMap({ o, status, phone }: { o: SkyObject; status: Status | null; phone: boolean }) {
  const [asking, setAsking] = useState(false)
  const [length, setLength] = useState(10)
  const [started, setStarted] = useState<string | null>(null)
  const { err, busy, run } = useAction()
  const [, setView] = useStackView()
  const whyId = useId()
  // another object, another card
  useEffect(() => { setAsking(false); setStarted(null) }, [o.id])
  const p = status?.mount?.pointing
  const far = p && o.ra_hours != null && o.dec_deg != null ? separationDeg(o.ra_hours, o.dec_deg, p.ra_hours, p.dec_deg) : null
  const running = status?.live_stack?.state === 'running'
  const why = phone ? t('plan.why.phone_read_only')
    : o.id.startsWith('body:') ? t('deepsky.ls.map_why_body')
      : running ? t('deepsky.ls.map_why_running')
        : whyNot(status) ?? (far != null && far > TOLERANCE_DEG ? t('deepsky.ls.map_why_far', { name: o.name, deg: String(Math.round(far)) }) : null)
  const start = () => void run(async () => {
    setView('stack')
    await api('POST', '/live-stack/start', { exposure_s: length, target_id: o.id })
    setAsking(false)
    setStarted(o.name)
  })
  return (
    <div className="ds-ls-map" data-testid="ds-ls-map">
      {!asking && <div className="btnrow"><button type="button" data-testid="ds-ls-map-button" disabled={!!why} aria-describedby={why ? whyId : undefined} onClick={() => { setStarted(null); setAsking(true) }}>{t('deepsky.ls.map_button')}</button></div>}
      {asking && (
        <div role="group" aria-label={t('deepsky.ls.map_button')} data-testid="ds-ls-map-ask">
          <p className="hint-text">{t('deepsky.ls.map_ask', { name: o.name })}</p>
          <div className="btnrow">
            <label>{t('deepsky.ls.frame_length')}
              <select value={length} data-testid="ds-ls-map-length" onChange={(e) => setLength(Number(e.target.value))}>{LENGTHS.map((n) => <option key={n} value={n}>{span(n)}</option>)}</select>
            </label>
            <button type="button" className="primary" data-testid="ds-ls-map-start" disabled={busy || !!why} onClick={start}>{t('deepsky.ls.start')}</button>
            <button type="button" data-testid="ds-ls-map-cancel" disabled={busy} onClick={() => setAsking(false)}>{t('deepsky.ls.map_cancel')}</button>
          </div>
        </div>
      )}
      {why && <p className="hint-text" id={whyId} data-why="" data-testid="ds-ls-map-why">{why}</p>}
      {started && (
        <p className="hint-text" role="status" data-testid="ds-ls-map-ack">
          {t('deepsky.ls.map_started', { name: started })}{' '}
          <button type="button" data-testid="ds-ls-map-open" onClick={() => goTo('#/monitor')}>{t('deepsky.ls.map_open_monitor')}</button>
        </p>
      )}
      <ErrorLine error={err} />
    </div>
  )
}
