import { managed } from '../../fleet/managed'
import { useEffect, useRef, useState } from 'react'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import { createPlan, deletePlan, importPlan, rememberDeleted, renamePlan, showPlans, switchPlan, usePlans, type Problem } from './api'
import { DryRunChip } from './DryRun'
import { NightPicker } from './Month'
import { Menu } from './Menu'
import { RunChip } from './RunChip'
import { setAdding, useAdding } from '../sequence/back'
import { goTo } from '../../shell/route'
import './plan.css'

type Mode = 'menu' | 'new' | 'rename' | 'delete'

function Name({ initial, ok, cancel, go, busy }: { initial: string; ok: string; cancel: () => void; go: (name: string) => void; busy: boolean }) {
  const [v, setV] = useState(initial)
  const input = useRef<HTMLInputElement>(null)
  useEffect(() => { input.current?.focus(); input.current?.select() }, [])
  const name = v.trim()
  return (
    <form className="plan-name-form" onSubmit={(e) => { e.preventDefault(); if (name) go(name) }}>
      <label><span>{t('plan.menu.name')}</span><input ref={input} type="text" maxLength={80} value={v} data-testid="plan-name-input" onChange={(e) => setV(e.target.value)} /></label>
      <div className="btnrow">
        <button type="submit" className="primary" data-testid="plan-name-ok" disabled={busy || !name}>{ok}</button>
        <button type="button" onClick={cancel}>{t('plan.menu.cancel')}</button>
      </div>
    </form>
  )
}

function Plans({ close }: { close: () => void }) {
  const p = usePlans()
  const [mode, setMode] = useState<Mode>('menu')
  const [err, setErr] = useState<Problem | null>(null)
  const [busy, setBusy] = useState(false)
  const file = useRef<HTMLInputElement>(null)
  const doc = p.doc
  const locked = !!p.running
  const run = async (f: () => Promise<Problem | null>, then: () => void = close) => {
    setBusy(true); setErr(null)
    const e = await f()
    setBusy(false)
    if (e) setErr(e); else then()
  }
  const onFile = async (f: File | undefined) => {
    if (!f) return
    const text = await f.text().catch(() => '')
    await run(() => importPlan(text))
  }
  if (mode === 'new') return <Name initial={t('plan.new_name')} ok={t('plan.menu.create')} busy={busy} cancel={() => setMode('menu')} go={(name) => void run(() => createPlan(name))} />
  if (mode === 'rename' && doc) return <Name initial={doc.name} ok={t('plan.menu.save')} busy={busy} cancel={() => setMode('menu')} go={(name) => void run(() => renamePlan(name))} />
  if (mode === 'delete' && doc) {
    return (
      <div className="plan-confirm" role="alertdialog" aria-label={t('plan.menu.delete')} data-testid="plan-delete-ask">
        <p>{t('plan.menu.delete_ask', { name: doc.name, count: doc.form.targets.length })}</p>
        <div className="btnrow">
          <button type="button" className="stop" data-testid="plan-delete-yes" disabled={busy} onClick={() => void run(async () => {
            const r = await deletePlan()
            if ('problem' in r) return r.problem
            rememberDeleted(r.doc)
            return null
          })}>{t('plan.menu.delete_yes')}</button>
          <button type="button" onClick={() => setMode('menu')}>{t('plan.menu.cancel')}</button>
        </div>
        <ErrorLine error={err?.text ?? null} />
      </div>
    )
  }
  return (
    <>
      <ul className="plan-plans" aria-label={t('plan.menu.plans')} data-testid="plan-plans">
        {p.plans.map((x) => (
          <li key={x.id}>
            <button type="button" role="menuitemradio" aria-checked={x.id === p.active} data-testid="plan-switch" data-plan={x.id} disabled={busy || x.id === p.active} onClick={() => void run(() => switchPlan(x.id))}>
              <span>{x.name}</span><span className="plan-sub">{t('plan.menu.targets', { count: x.targets })}</span>
            </button>
          </li>
        ))}
      </ul>
      <div className="plan-actions-list">
        <button type="button" role="menuitem" data-testid="plan-new" onClick={() => setMode('new')}>{t('plan.menu.new')}</button>
        <button type="button" role="menuitem" data-testid="plan-copy" disabled={!doc || busy} onClick={() => doc && void run(() => createPlan(t('plan.copy_name', { name: doc.name }), doc.id))}>{t('plan.menu.copy')}</button>
        <button type="button" role="menuitem" data-testid="plan-rename" disabled={!doc || locked} onClick={() => setMode('rename')}>{t('plan.menu.rename')}</button>
        <button type="button" role="menuitem" data-testid="plan-import" disabled={busy} onClick={() => file.current?.click()}>{t('plan.menu.import')}</button>
        {doc && !managed ? <a role="menuitem" className="btn" data-testid="plan-export" href={`/api/plans/${encodeURIComponent(doc.id)}/export?format=json`} download>{t('plan.menu.export')}</a> : <button type="button" role="menuitem" disabled>{t('plan.menu.export')}</button>}
        <button type="button" role="menuitem" className="plan-danger" data-testid="plan-delete" disabled={!doc || locked} onClick={() => setMode('delete')}>{t('plan.menu.delete')}</button>
      </div>
      {locked && <p className="hint-text" data-why="">{t('plan.why.running')}</p>}
      <input ref={file} type="file" accept="application/json,.json" hidden data-testid="plan-import-file" onChange={(e) => { void onFile(e.target.files?.[0]); e.target.value = '' }} />
      <ErrorLine error={err?.text ?? null} />
    </>
  )
}

/** The toolbar of Targets: the plan picker (switch, new, duplicate, rename, import, export, delete), the night picker and the chips. `plain` (Frame): the picker alone. */
export function PlanBar({ plain }: { plain?: boolean }) {
  const p = usePlans()
  useEffect(() => { showPlans() }, [])
  const adding = useAdding()
  const label = p.doc ? t('plan.bar.picker', { name: p.doc.name }) : t('plan.bar.no_plan')
  return (
    <>
      <Menu label={t('plan.bar.menu')} text={<>{label}<span aria-hidden="true"> {'\u25be'}</span></>} testid="plan-picker" className="plan-picker">{(close) => <Plans close={close} />}</Menu>
      {!plain && <NightPicker phone={false} />}
      {!plain && <DryRunChip />}
      {!plain && adding && <button type="button" className="ds-chip on" data-testid="back-to-night" onClick={() => { setAdding(false); goTo('#/sequence') }}>{t('seq.night.back')}</button>}
      <RunChip />
    </>
  )
}
