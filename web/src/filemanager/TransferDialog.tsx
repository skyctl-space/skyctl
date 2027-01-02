import { useEffect, useMemo, useRef, useState } from 'react'
import { api } from '../api'
import { ErrorLine } from '../components/ui'
import { t } from '../i18n'
import { bytes } from './format'
import { checkText, refusalText } from './serverText'
import type { Device, Plan } from './types'

type Op = 'copy' | 'move'
interface Ask { device: Device; paths: string[]; /** how many of the chosen are folders: the button says folders when all are */ folders: number }
type Planned = { plan: Plan } | { error: string } | { loading: true }

const MARK: Record<string, string> = { ok: '✓', warn: '▲', block: '◆', info: '●' }

export const whatWords = (n: number, folders: number): string => (folders === n ? t('fm.what_folders', { count: n }) : t('fm.what_items', { count: n }))

/** Copy to / Move to (design 2.4): the destinations with their room, what goes with the items, the checks of the server's plan, and the one button that says what it does. */
export function TransferDialog({ ask, devices, initialOp, onClose, onStarted }: { ask: Ask; devices: Device[]; initialOp: Op; onClose: () => void; onStarted: () => void }) {
  const [op, setOp] = useState<Op>(initialOp)
  const [stacks, setStacks] = useState(true)
  const [cal, setCal] = useState(true)
  const [to, setTo] = useState<string | null>(null)
  const [plans, setPlans] = useState<Record<string, Planned>>({})
  const [confirm, setConfirm] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [again, setAgain] = useState(0)
  const gen = useRef(0)
  const others = useMemo(() => devices.filter((d) => d.id !== ask.device.id), [devices, ask.device.id])
  const closeRef = useRef<HTMLButtonElement>(null)
  const askKey = ask.paths.join('\n')

  // one plan per destination: the destination list shows each one's room, or why it cannot take this (the server decides, the page only shows)
  useEffect(() => {
    const mine = ++gen.current
    setConfirm(false)
    setPlans(Object.fromEntries(others.filter((d) => !d.read_only && !d.problem).map((d) => [d.id, { loading: true } as Planned])))
    for (const d of others) {
      if (d.read_only || d.problem) continue
      api<Plan>('POST', '/transfer/plan', { op, from: { device: ask.device.id, paths: ask.paths }, to: { device: d.id }, with_stacks: stacks, with_calibration: cal })
        .then((plan) => { if (gen.current === mine) setPlans((p) => ({ ...p, [d.id]: { plan } })) })
        .catch((e) => { if (gen.current === mine) setPlans((p) => ({ ...p, [d.id]: { error: e instanceof Error ? e.message : String(e) } })) })
    }
  }, [op, stacks, cal, again, askKey, others.map((d) => d.id).join('|')]) // eslint-disable-line react-hooks/exhaustive-deps

  // why a destination is greyed, or null when it can be chosen
  const why = (d: Device): string | null => {
    if (d.read_only) return t('fm.dest_read_only')
    if (d.problem) return d.problem
    const p = plans[d.id]
    if (!p || 'loading' in p) return null
    if ('error' in p) return p.error
    const fat = p.plan.refused.find((r) => r.reason_key === 'transfer.refuse.fat32')
    if (fat) return refusalText(fat)
    const block = p.plan.checks.find((c) => c.level === 'block')
    if (!p.plan.can_start && block) return checkText(block)
    return null
  }
  const ready = (d: Device) => { const p = plans[d.id]; return !!p && 'plan' in p && why(d) == null }
  useEffect(() => {
    if (to && ready(others.find((d) => d.id === to)!)) return
    const first = others.find(ready)
    setTo(first ? first.id : null)
  }, [plans]) // eslint-disable-line react-hooks/exhaustive-deps

  const chosen = to ? plans[to] : undefined
  const plan = chosen && 'plan' in chosen ? chosen.plan : null
  const dest = others.find((d) => d.id === to) ?? null
  const stackUnits = plan?.units.filter((u) => u.kind === 'stack') ?? []
  const masterUnits = plan?.units.filter((u) => u.kind === 'master') ?? []
  const main = plan?.units.filter((u) => u.kind !== 'stack' && u.kind !== 'master') ?? []
  const what = whatWords(ask.paths.length, ask.folders)
  const loading = !!chosen && 'loading' in chosen

  const start = async () => {
    if (!plan) return
    setErr(null); setBusy(true)
    try {
      await api('POST', op === 'move' ? '/transfer/move' : '/transfer/copy', op === 'move' ? { token: plan.token, confirm: true } : { token: plan.token })
      onStarted()
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e))
      setConfirm(false); setAgain((n) => n + 1) // a stale plan: plan again
    }
    setBusy(false)
  }
  const refusedHere = plan?.refused.filter((r) => r.reason_key !== 'transfer.refuse.fat32') ?? []
  const title = t(op === 'move' ? 'fm.title_move_from' : 'fm.title_copy', { what, from: ask.device.label })

  return (
    <div className="fmx-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose() }}>
      <div className="fmx-sheet" role="dialog" aria-modal="true" aria-label={title} data-testid="fm-transfer">
        <div className="fmx-sh">
          <h3>{title}</h3>
          <button ref={closeRef} type="button" className="fmx-x" aria-label={t('fm.close')} onClick={onClose}>✕</button>
        </div>
        <div className="fmx-sb">
          <div className="fmx-two">
            <div>
              <div className="fmx-seg" role="radiogroup" aria-label={t('fm.copy_or_move')}>
                <button type="button" role="radio" aria-checked={op === 'copy'} className={op === 'copy' ? 'on' : ''} onClick={() => setOp('copy')}>{t('fm.op_copy')}</button>
                <button type="button" role="radio" aria-checked={op === 'move'} className={op === 'move' ? 'on' : ''} onClick={() => setOp('move')}>{t('fm.op_move')}</button>
              </div>
              <div className="fmx-lbl">{t('fm.to_upper')}</div>
              <div role="radiogroup" aria-label={t('fm.to')}>
                {others.length === 0 ? <p className="fmx-faint">{t('fm.no_other_places')}</p> : null}
                {others.map((d) => {
                  const w = why(d)
                  const p = plans[d.id]
                  const pl = p && 'plan' in p ? p.plan : null
                  const used = d.total && d.free != null ? 1 - d.free / d.total : 0
                  const add = pl && d.total ? pl.needed_bytes / d.total : 0
                  const on = to === d.id
                  return (
                    <button type="button" key={d.id} role="radio" aria-checked={on} disabled={!!w} className={`fmx-dest${on ? ' on' : ''}${w ? ' dis' : ''}`} data-testid="fm-dest" onClick={() => setTo(d.id)}>
                      <span className="fmx-rad" />
                      <span className="fmx-m">
                        <b>{d.label}</b>
                        <span>{w ?? (pl ? `${d.fstype ?? ''} · ${t('fm.dest_room', { free: bytes(pl.free), after: bytes(pl.free_after) })}${pl.lands_in !== 'skyctl' ? ` · ${t('fm.dest_lands', { folder: `${pl.lands_in}/` })}` : ''}` : `${d.fstype ?? ''} · ${t('fm.free_plain', { free: bytes(d.free) })}`)}</span>
                      </span>
                      {!w && d.total ? <span className="fmx-bar"><i style={{ width: `${used * 100}%` }} /><i className="add" style={{ left: `${used * 100}%`, width: `${Math.min(add, 1 - used) * 100}%` }} /></span> : null}
                    </button>
                  )
                })}
              </div>
              <div className="fmx-lbl">{t('fm.with_them_upper')}</div>
              <label className="fmx-opt"><input type="checkbox" checked={stacks} onChange={(e) => setStacks(e.target.checked)} /><span className="fmx-m">{t('fm.opt_stacks')}<span>{stackUnits.length ? t(op === 'move' ? 'fm.opt_stacks_move' : 'fm.opt_stacks_sub', { count: stackUnits.length, size: bytes(stackUnits.reduce((a, u) => a + u.bytes, 0)) }) : stacks && plan ? t('fm.opt_stacks_none') : t('fm.opt_stacks_off')}</span></span></label>
              <label className="fmx-opt"><input type="checkbox" checked={cal} onChange={(e) => setCal(e.target.checked)} /><span className="fmx-m">{t('fm.opt_cal')}<span>{masterUnits.length ? t('fm.opt_cal_sub', { count: masterUnits.length, size: bytes(masterUnits.reduce((a, u) => a + u.bytes, 0)) }) : cal && plan ? t('fm.opt_cal_none') : t('fm.opt_cal_off')}</span></span></label>
            </div>
            <div className="fmx-right">
              {plan ? (
                <div className="fmx-moved">
                  <div className="fmx-lbl">{t(op === 'move' ? 'fm.what_is_moved' : 'fm.what_is_copied')}</div>
                  <ul className="fmx-units">
                    {main.map((u) => <li key={u.name}><span className="fmx-m"><b>{u.name}</b><span>{t('fm.unit_files', { count: u.files })}</span></span><span className="fmx-sz">{bytes(u.bytes)}</span></li>)}
                    {stackUnits.length ? <li><span className="fmx-m"><b>{t('fm.n_stacks', { count: stackUnits.length })}</b></span><span className="fmx-sz">{bytes(stackUnits.reduce((a, u) => a + u.bytes, 0))}</span></li> : null}
                    {masterUnits.length ? <li><span className="fmx-m"><b>{t('fm.n_masters', { count: masterUnits.length })}</b></span><span className="fmx-sz">{bytes(masterUnits.reduce((a, u) => a + u.bytes, 0))}</span></li> : null}
                  </ul>
                </div>
              ) : null}
              <div className="fmx-lbl">{t('fm.checks_upper')}</div>
              {loading ? <p className="fmx-faint" role="status">{t('fm.planning')}</p> : null}
              {plan ? (
                <ul className="fmx-chk" data-testid="fm-checks">
                  {plan.checks.filter((c) => !c.key.endsWith('.estimate')).map((c) => <li key={c.key} className={c.level}><span className="fmx-mk" aria-hidden="true">{MARK[c.level]}</span><span>{checkText(c)}</span></li>)}
                  {refusedHere.map((r) => <li key={r.path} className="warn"><span className="fmx-mk" aria-hidden="true">▲</span><span>{r.path}: {refusalText(r)}</span></li>)}
                  {plan.skipped.length ? <li className="info"><span className="fmx-mk" aria-hidden="true">●</span><span>{t('fm.skipped_n', { count: plan.skipped.length })}</span></li> : null}
                  <li className="ok"><span className="fmx-mk" aria-hidden="true">✓</span><span>{t('fm.check_readback', { to: dest?.label ?? '' })}</span></li>
                </ul>
              ) : !loading ? <p className="fmx-faint">{others.length ? t('fm.choose_a_place') : ''}</p> : null}
            </div>
          </div>
          <ErrorLine error={err} />
        </div>
        <div className="fmx-sf">
          {plan ? <p className="fmx-note">{t(op === 'move' ? 'fm.estimate_move' : 'fm.estimate_copy', { count: plan.files, minutes: Math.max(1, Math.round(plan.estimate_s / 60)) })}</p> : null}
          {confirm && plan ? (
            <div className="fmx-box bad" role="alertdialog" aria-label={t('fm.move_confirm_title')}>
              <b>{t('fm.move_confirm_title')}</b>
              <p>{t('fm.move_confirm_body', { from: ask.device.label, to: plan.to.label })}</p>
              <div className="fmx-row"><button type="button" onClick={() => setConfirm(false)}>{t('fm.back')}</button><button type="button" className="primary" disabled={busy} onClick={start}>{t('fm.move_confirm_go')}</button></div>
            </div>
          ) : (
            <div className="fmx-row">
              <button type="button" className="fmx-cancel" onClick={onClose}>{t('fm.cancel')}</button>
              <button type="button" className="primary fmx-grow" data-testid="fm-go" disabled={!plan || !plan.can_start || busy} onClick={() => (op === 'move' ? setConfirm(true) : start())}>{plan ? t(op === 'move' ? 'fm.btn_move' : 'fm.btn_copy', { what, size: bytes(plan.bytes) }) : t(op === 'move' ? 'fm.btn_move_plain' : 'fm.btn_copy_plain')}</button>
            </div>
          )}
        </div>
      </div>
    </div>
  )
}
