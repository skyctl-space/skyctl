// *Add to the other scope's night* (mockup 12-one-targets): in the object card's menu, one row per other scope this page can run.
import { useEffect, useState } from 'react'
import { t } from '../i18n'
import { Menu } from '../deepsky/plan/Menu'
import { scopeOf } from './Card'
import { addToScope, idOf, type Added } from './nights'
import type { Box } from './store'

const ACK_MS = 10_000

export function AddElsewhere({ id, name, others }: { id: string; name: string; others: Box[] }) {
  const [busy, setBusy] = useState(false)
  const [done, setDone] = useState<(Added & { scope: string }) | null>(null)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => { setDone(null); setError(null) }, [id])
  useEffect(() => {
    if (!done) return
    const h = window.setTimeout(() => setDone(null), ACK_MS)
    return () => window.clearTimeout(h)
  }, [done])
  if (!others.length) return null
  // a custom object is kept on one box; a planet is not a deep-sky target
  const why = id.startsWith('body:') ? t('plan.why.body_target') : id.startsWith('user:') ? t('fleet.add_why_custom') : null
  const fail = (e: unknown) => setError((e as Error).message)
  const add = (b: Box) => {
    const scope = scopeOf(b)
    setBusy(true); setError(null); setDone(null)
    addToScope(b, id).then((r) => setDone({ ...r, scope }), fail).finally(() => setBusy(false))
  }
  return (
    <>
      <Menu label={t('fleet.add_elsewhere')} text={'\u22ef'} testid="fleet-add-to" className="fleet-add-to">{(close) => (
        <div className="plan-actions-list">
          {others.map((b) => <button key={idOf(b)} type="button" role="menuitem" data-testid="fleet-add-to-scope" data-box={idOf(b)} disabled={busy || !!why || !!b.problem} onClick={() => { close(); add(b) }}>{t('fleet.add_named_night', { name: scopeOf(b) })}</button>)}
          <p className="hint-text" data-why="">{why ?? t('fleet.add_note')}</p>
        </div>
      )}</Menu>
      {done && (
        <p className="hint-text fleet-line" role="status" data-testid="fleet-add-ack">
          {t('fleet.added_to', { object: name, plan: done.plan, name: done.scope })}{' '}
          <button type="button" data-testid="fleet-add-undo" disabled={busy} onClick={() => { setBusy(true); done.undo().then(() => setDone(null), fail).finally(() => setBusy(false)) }}>{t('plan.undo')}</button>
        </p>
      )}
      {error && <p className="fleet-problem fleet-line" role="alert">{error}</p>}
    </>
  )
}
