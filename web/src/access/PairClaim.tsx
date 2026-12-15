import { useEffect, useState, useSyncExternalStore } from 'react'
import { Modal } from '../components/Modal'
import { ErrorLine, useAction } from '../components/ui'
import { t } from '../i18n'
import { authCall, guessDeviceName, refreshAuth, setClaiming, useAuth } from './auth'
import { clock, useCountdown } from './useCountdown'

/**
 * The phone's side of a pairing (A4d): the QR code opens `http://<box>/#pair=<id>.<secret>`. The secret is taken out of the address at once
 * (`history.replaceState`), kept only in memory, and sent to the box only when the person taps Connect: a link alone never signs a phone in.
 * Nothing about it is stored (not in `localStorage`, not in a cookie) and it is never put in a log.
 */
let secret: string | null = null
const listeners = new Set<() => void>()
const emit = () => listeners.forEach((l) => l())

/** Reads `#pair=` out of the address and removes it. Called when the page loads and when the hash changes. */
export function takePairFragment(): void {
  if (typeof window === 'undefined') return
  const m = /^#pair=([A-Za-z0-9._~-]{8,200})$/.exec(window.location.hash)
  if (!m) return
  secret = m[1]
  window.history.replaceState(window.history.state, '', window.location.pathname + window.location.search)
  emit()
}
takePairFragment() // before anything else can read or log the address
if (typeof window !== 'undefined') window.addEventListener('hashchange', takePairFragment)

const drop = () => { secret = null; emit() }

export function PairClaim() {
  const held = useSyncExternalStore((l) => { listeners.add(l); return () => { listeners.delete(l) } }, () => secret)
  useEffect(() => { setClaiming(!!held); if (held) void refreshAuth(); return () => setClaiming(false) }, [held])
  if (!held) return null
  return <Claim secret={held} />
}

function Claim({ secret: s }: { secret: string }) {
  const { hello } = useAuth()
  const [name, setName] = useState(guessDeviceName())
  const [until, setUntil] = useState<number | null>(null)
  const [pace, setPace] = useState(false)
  const [fail, setFail] = useState<string | null>(null)
  const left = useCountdown(until)
  const act = useAction()
  const locked = until != null && left > 0
  const connect = () => act.run(async () => {
    setFail(null)
    const r = await authCall('POST', '/auth/pair', { secret: s, label: name.trim() || guessDeviceName() })
    if (r.ok) { drop(); await refreshAuth(); window.dispatchEvent(new Event('skyctl:signed-in')); return }
    if (r.status === 429) { setUntil(Date.now() + (r.retryAfterS ?? 60) * 1000); setPace(r.key === 'error.access.throttled'); return }
    setFail(t('access.claim_failed'))
  })
  const box = hello?.name ?? ''
  return (
    <Modal title={t('access.claim_title', { box_name: box })} onClose={drop} className="auth-modal">
      <div className="modal-view" data-testid="claim-sheet">
        <div className="modal-body">
          <p>{t('access.claim_text')}</p>
          <div className="field">
            <label htmlFor="claim-name">{t('access.name_this_device')}</label>
            <input id="claim-name" value={name} maxLength={40} onChange={(e) => setName(e.target.value)} />
          </div>
          <p className="hint-text">{t('access.claim_what_it_can')}</p>
          {fail && <p className="field-err" role="alert">{fail}</p>}
          {locked && <p className="field-err" role="alert">{pace ? t('access.throttled', clock(left)) : t('access.code_locked', clock(left))}</p>}
          <ErrorLine error={act.err} />
        </div>
        <div className="modal-foot">
          <div className="btnrow">
            <button type="button" className="grow" onClick={drop}>{t('access.not_now')}</button>
            <button type="button" className="primary grow" disabled={act.busy || locked} onClick={connect}>{t('access.connect')}</button>
          </div>
        </div>
      </div>
    </Modal>
  )
}
