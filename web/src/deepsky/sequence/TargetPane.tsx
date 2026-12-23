import { useEffect, useRef, useState } from 'react'
import type { Status } from '../../api'
import { FilterPick } from '../../components/FilterPick'
import { Term } from '../../components/Term'
import { Field } from '../../components/ui'
import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { useCard } from '../../sky/skyCard'
import { openSettings } from '../../boxsettings/route'
import { useHorizon } from '../limits/horizon'
import { LimitLine } from '../limits/LimitLine'
import { moonOf, ruleFor, setMoon } from '../limits/moon'
import { NextNights } from '../limits/NextNights'
import '../limits/limits.css'
import { Centre } from '../capture/Centre'
import { exposureOf } from '../capture/store'
import { FilterMark } from '../monitor/Chips'
import { Curve } from '../plan/Curve'
import { checkIssues, checkTarget, type CheckDoc, type Constraints, type OnError, type PlanBlock, type PlanDoc, type PlanForm, type PlanTargetDoc } from '../plan/api'
import { Issues } from '../plan/PlanTargets'
import { span, useProgress } from '../review/data'
import { TargetDisc } from '../TargetDisc'
import { Num, Sel, TimeIn, Toggle } from './fields'
import { goalShown, wantedGoal } from './goal'
import { PanelsBlock } from './PanelsBlock'
import { mosaicOf } from '../mosaic/model'
import { selectNode } from './model'
import { PRESETS, presetBlocks, presetMissing, type PresetId } from './presets'

const MAX_HOURS = 1000 // the box refuses more
const MAX_BLOCKS = 12
const secs = (v: number) => String(Math.round(v * 100) / 100)
const length = (b: PlanBlock, rounds: number) => b.count * b.exposure_s * rounds

export const FilterBadge = ({ name }: { name: string }) => <FilterMark name={name || t('seq.night.no_filter')} />

/** The preset: choosing one fills the filters (matched to the wheel's names); one the wheel cannot serve is greyed and says which filter it lacks. */
function Presets({ status, target, off, edit }: { status: Status | null; target: PlanTargetDoc; off: boolean; edit: (m: (x: PlanTargetDoc) => void) => void }) {
  const wheel = status?.filter_wheel?.filters ?? null
  const names = (target.blocks ?? []).map((b) => b.filter ?? '')
  const current = PRESETS.find((p) => !presetMissing(p.id, wheel) && presetBlocks(p.id, wheel, target.blocks ?? []).map((b) => b.filter).join('|') === names.join('|'))
  return (
    <div data-testid="insp-presets">
      <Field label={t('seq.insp.preset')}>
        {(id) => (
          <select id={id} data-testid="insp-preset" value={current?.id ?? ''} disabled={off} onChange={(e) => {
            const pid = e.target.value as PresetId
            // the Moon rule follows the preset while it is still the one the filters gave; a choice of the person stays
            if (pid) edit((x) => {
              const follows = moonOf(x.constraints) === ruleFor(x.blocks ?? [])
              x.blocks = presetBlocks(pid, wheel, x.blocks ?? [])
              if (follows) x.constraints = setMoon(x.constraints, ruleFor(x.blocks))
            })
          }}>
            <option value="">{t('seq.insp.preset_custom')}</option>
            {PRESETS.map((p) => {
              const miss = presetMissing(p.id, wheel)
              const why = !miss ? '' : 'nowheel' in miss ? t('seq.insp.preset_no_wheel') : t('seq.insp.preset_no_filter', { filter: miss.filter })
              return <option key={p.id} value={p.id} disabled={!!miss} data-why={why || undefined}>{why ? `${t(`seq.insp.preset_${p.id}`)} (${why})` : t(`seq.insp.preset_${p.id}`)}</option>
            })}
          </select>
        )}
      </Field>
    </div>
  )
}

/** The goal across nights of the selected filter, in its box, with the light kept so far and what tonight adds. Blank means no goal. */
function Goal({ doc, status, target, block, off, edit }: { doc: PlanDoc; status: Status | null; target: PlanTargetDoc; block: PlanBlock; off: boolean; edit: (m: (x: PlanTargetDoc) => void) => void }) {
  const filter = block.filter ?? ''
  const value = target.goal_h?.[filter] ?? null
  const progress = useProgress(doc.id, `${doc.rev}|${status?.filter_plan?.frames_done ?? 0}`).find((x) => x.id === target.id)
  const kept = progress ? progress.nights.reduce((s, n) => s + (n.kept_s[filter] ?? 0), 0) : null
  const box = useRef<HTMLDivElement>(null)
  const [asked] = useState(() => wantedGoal() === target.id)
  useEffect(() => {
    if (!asked) return
    const h = window.setTimeout(() => { box.current?.querySelector('input')?.focus(); goalShown() }, 150)
    return () => window.clearTimeout(h)
  }, [asked])
  return (
    <div className="insp-goal" data-testid="insp-goal-box" ref={box}>
      <Num id="goal" label={t(mosaicOf(target) ? 'mosaic.goal_panel' : 'seq.insp.goal')} nullable min={0} max={MAX_HOURS} value={value} disabled={off} onSet={(v) => edit((x) => {
        const next = { ...(x.goal_h ?? {}) }
        if (!v) delete next[filter]; else next[filter] = v
        if (Object.keys(next).length) x.goal_h = next; else delete x.goal_h
      })} />
      <p className="hint-text">{kept !== null && <span data-testid="insp-goal-kept">{t('seq.insp.goal_kept', { time: span(kept) })}<br /></span>}{t('seq.insp.goal_tonight', { time: span(length(block, target.rounds ?? 1)) })}</p>
    </div>
  )
}

/** The target's filters: rows that select, and ONE editor box for the selected one. */
function Filters({ c, doc, target, selected, off, edit }: { c: PanelCtx; doc: PlanDoc; target: PlanTargetDoc; selected: PlanBlock | null; off: boolean; edit: (m: (x: PlanTargetDoc) => void) => void }) {
  const status = c.status
  const blocks = target.blocks ?? []
  const gain = status?.camera?.controls.find((x) => x.id === 'gain')
  const exp = exposureOf(status)
  const camS = exp ? Math.round((exp.value / 1e6) * 1000) / 1000 : 0
  const i = selected ? blocks.findIndex((b) => b.id === selected.id) : -1
  const set = (p: Partial<PlanBlock>) => edit((x) => { const b = x.blocks?.[i]; if (b) Object.assign(b, p) })
  return (
    <>
      <ul className="insp-blocks" data-testid="ds-steps">
        {blocks.length === 0 && <li className="hint-text" data-testid="ds-no-blocks">{t('deepsky.no_blocks')}</li>}
        {blocks.map((b, k) => (
          <li key={b.id || k}>
            <button type="button" className="insp-block" data-testid="ds-step" data-enabled={b.enabled === false ? 'off' : 'on'} aria-pressed={k === i} onClick={() => selectNode(`${target.id}.${b.id}.expose`)}>
              <FilterBadge name={b.filter ?? ''} />
              <span>{t('seq.node.expose', { count: b.count, seconds: secs(b.exposure_s || camS) })}</span>
              <small>{b.enabled === false ? t('seq.tree.off') : mosaicOf(target) ? t('mosaic.a_panel', { time: span(length(b, target.rounds ?? 1)) }) : span(length(b, target.rounds ?? 1))}</small>
            </button>
          </li>
        ))}
      </ul>
      <div className="btnrow">
        <button type="button" data-testid="ds-add-step" disabled={off || blocks.length >= MAX_BLOCKS} onClick={() => edit((x) => { x.blocks = [...(x.blocks ?? []), { id: '', enabled: true, filter: '', exposure_s: blocks[blocks.length - 1]?.exposure_s || camS || 120, count: blocks[blocks.length - 1]?.count ?? 20, gain: null }] })}>{t('seq.insp.add_filter')}</button>
        <span className="ds-facts" data-testid="ds-plan-term"><Term id="filter-plan" /></span>
      </div>
      {selected && i >= 0 && (
        <div className="insp-box" data-testid="insp-box" key={selected.id}>
          <div className="insp-box-head"><FilterBadge name={selected.filter ?? ''} /><span>{t(mosaicOf(target) ? 'mosaic.this_filter' : 'seq.insp.this_filter')}</span>
            <button type="button" className="linklike" data-testid="insp-remove-filter" disabled={off || blocks.length <= 1} onClick={() => { selectNode(target.id); edit((x) => { x.blocks = (x.blocks ?? []).filter((_, k) => k !== i) }) }}>{t('seq.insp.remove_filter')}</button></div>
          <FilterPick status={status} label={t('seq.insp.filter')} value={selected.filter ?? ''} onChange={(filter) => { if (!off) set({ filter }) }} deepSky />
          <div className="insp-grid">
            <Num id="seconds" label={t('seq.insp.seconds')} value={selected.exposure_s || camS} min={exp ? exp.min / 1e6 : 0.001} max={3600} disabled={off} onSet={(v) => set({ exposure_s: v ?? 1 })} />
            <Num id="frames" label={t('seq.insp.frames')} value={selected.count} min={1} max={100000} integer disabled={off} onSet={(v) => set({ count: v ?? 1 })} />
            <Num id="gain" label={t('seq.insp.gain')} nullable value={selected.gain ?? null} placeholder={gain ? String(gain.value) : ''} min={gain?.min ?? 0} max={gain?.max ?? 10000} disabled={off} why={gain ? null : t('plan.why.no_gain')} onSet={(v) => set({ gain: v })} />
          </div>
          {!mosaicOf(target) && <Goal doc={doc} status={status} target={target} block={selected} off={off} edit={edit} />}
        </div>
      )}
    </>
  )
}

type EndKind = 'done' | 'next' | 'time' | 'low'
const endKind = (e: PlanTargetDoc['end']): EndKind => (e?.at_local ? 'time' : e?.below_alt_deg != null ? 'low' : e?.at_next_start === false ? 'done' : 'next')

/** Start (one choice) and End (the first of the box's end rules that comes) of the target. */
function StartEnd({ target, off, edit }: { target: PlanTargetDoc; off: boolean; edit: (m: (x: PlanTargetDoc) => void) => void }) {
  const rule = target.start?.rule ?? 'asap'
  const [askStart, setAskStart] = useState(false)
  const [askEnd, setAskEnd] = useState(false)
  const start = askStart ? 'at_time' : rule
  const end: EndKind = askEnd ? 'time' : endKind(target.end)
  const minAlt = typeof target.constraints?.min_alt_deg === 'number' ? target.constraints.min_alt_deg : null
  const setEnd = (p: NonNullable<PlanTargetDoc['end']>) => edit((x) => { x.end = { ...(x.end ?? {}), ...p } })
  return (
    <div className="insp-grid" data-testid="ds-target-rules">
      <Sel id="start" label={t('deepsky.start_rule')} value={start} disabled={off} options={[{ value: 'asap', label: t('seq.start.asap') }, { value: 'at_time', label: t('seq.start.at_time') }, { value: 'when_up', label: t('seq.start.when_up') }]}
        onChange={(v) => { setAskStart(v === 'at_time' && rule !== 'at_time'); if (v !== 'at_time') edit((x) => { x.start = { rule: v as 'asap' | 'when_up', at_local: null } }) }} />
      {start === 'at_time' && <TimeIn id="start_time" label={t('seq.insp.at')} value={target.start?.rule === 'at_time' ? target.start.at_local : null} disabled={off} onSet={(v) => { setAskStart(false); edit((x) => { x.start = v ? { rule: 'at_time', at_local: v } : { rule: 'asap', at_local: null } }) }} />}
      {start === 'when_up' && <Num id="above" label={t('seq.insp.above')} nullable min={0} max={89} value={target.start?.above_deg ?? null} placeholder={minAlt == null ? '' : String(minAlt)} disabled={off} onSet={(v) => edit((x) => { x.start = { rule: 'when_up', at_local: null, ...(v == null ? {} : { above_deg: v }) } })} />}
      <Sel id="end" label={t('seq.insp.end')} value={end} disabled={off} options={[{ value: 'next', label: t('seq.end.next') }, { value: 'done', label: t('seq.end.done') }, { value: 'time', label: t('seq.end.time') }, { value: 'low', label: t('seq.end.low') }]}
        onChange={(v) => {
          setAskEnd(v === 'time' && !target.end?.at_local)
          if (v === 'done') setEnd({ when_done: true, at_next_start: false, at_local: null, below_alt_deg: null })
          if (v === 'next') setEnd({ when_done: true, at_next_start: true, at_local: null, below_alt_deg: null })
          if (v === 'low') setEnd({ at_local: null, below_alt_deg: 30 })
        }} />
      {end === 'time' && <TimeIn id="end_at" label={t('seq.insp.at')} value={target.end?.at_local ?? null} disabled={off} onSet={(v) => { setAskEnd(false); setEnd({ at_local: v, below_alt_deg: null }) }} />}
      {end === 'low' && <Num id="end_low" label={t('seq.insp.below')} min={0} max={90} value={target.end?.below_alt_deg ?? 30} disabled={off} onSet={(v) => setEnd({ below_alt_deg: v })} />}
    </div>
  )
}

/** Everything the simple view leaves out, behind one fold whose closed line says what is inside. */
function Advanced({ c, doc, target, block, off, edit }: { c: PanelCtx; doc: PlanDoc; target: PlanTargetDoc; block: PlanBlock | null; off: boolean; edit: (m: (x: PlanTargetDoc) => void) => void }) {
  const status = c.status
  const con = target.constraints ?? {}
  const minAlt = con.min_alt_deg ?? null, maxAlt = con.max_alt_deg ?? null, moon = con.moon_min_sep_deg ?? null
  const rule = moonOf(con)
  const horizon = useHorizon().points.length > 0
  const setCon = (p: Constraints) => edit((x) => { x.constraints = { ...(x.constraints ?? {}), ...p } })
  const angle = target.framing?.angle_deg ?? null
  const fail = target.on_error ?? {}
  const def = doc.form.defaults?.on_error ?? {}
  const i = block ? (target.blocks ?? []).findIndex((b) => b.id === block.id) : -1
  const setBlock = (p: Partial<PlanBlock>) => edit((x) => { const b = x.blocks?.[i]; if (b) Object.assign(b, p) })
  const setFail = (p: OnError) => edit((x) => {
    const next: Record<string, unknown> = { ...(x.on_error ?? {}), ...p }
    for (const k of Object.keys(next)) if (next[k] === undefined || next[k] === '') delete next[k]
    if (Object.keys(next).length) x.on_error = next; else delete x.on_error
  })
  const noFocuser = status?.focuser ? null : t('plan.why.no_focuser')
  const summary = [
    minAlt != null ? t(horizon ? 'limits.adv_alt_horizon' : 'seq.adv.alt', { alt: String(minAlt) }) : null,
    maxAlt != null ? t('limits.adv_under', { alt: String(maxAlt) }) : null,
    rule === 'down' ? t('limits.adv_moon_down') : moon != null ? t('seq.adv.moon', { deg: String(moon) }) : null,
    target.centre_on_start !== false ? t('seq.adv.centre') : null,
    angle != null ? t('seq.adv.angle', { angle: String(angle) }) : t('seq.adv.no_angle'),
    block ? t('seq.adv.bin', { bin: String(block.bin ?? 1) }) : null,
  ].filter(Boolean).join(' · ')
  const idle = !status || status.capture.state === 'idle'
  return (
    <details className="seq-advanced" data-testid="insp-advanced">
      <summary>{t('seq.insp.advanced')}<small data-testid="insp-advanced-list">{summary}</small></summary>
      <div className="insp-grid">
        <Num id="min_alt" label={t('seq.insp.min_alt')} nullable min={0} max={89} value={minAlt} disabled={off} onSet={(v) => setCon({ min_alt_deg: v })} />
        <Num id="max_alt" label={t('limits.max_alt')} nullable min={0} max={90} value={maxAlt} disabled={off} onSet={(v) => setCon({ max_alt_deg: v })} />
      </div>
      {horizon && <p className="hint-text" data-testid="insp-horizon-note">{t('limits.and_horizon')} <button type="button" className="linklike" onClick={() => openSettings('site')}>{t('limits.settings_link')}</button></p>}
      <div className="insp-moon" role="group" aria-label={t('limits.moon')}>
        <span className="hint-text">{t('limits.moon')}</span>
        <div className="seg">
          {(['none', 'far', 'down'] as const).map((v) => <button key={v} type="button" className={rule === v ? 'on' : ''} aria-pressed={rule === v} data-testid={`insp-moon-${v}`} disabled={off} onClick={() => edit((x) => { x.constraints = setMoon(x.constraints, v) })}>{t(`limits.moon_${v}`)}</button>)}
        </div>
        {rule === 'far' && <>
          <div className="insp-grid">
            <Num id="moon_sep" label={t('limits.moon_away')} nullable min={0} max={180} value={moon} disabled={off} onSet={(v) => setCon({ moon_min_sep_deg: v })} />
            <Num id="moon_lit" label={t('limits.moon_lit')} nullable min={0} max={100} value={con.moon_max_illumination_pct ?? null} disabled={off} onSet={(v) => setCon({ moon_max_illumination_pct: v })} />
          </div>
          <p className="hint-text">{t('limits.moon_far_note')}</p>
        </>}
        {rule === 'down' && <NextNights plan={doc} target={target.id} />}
      </div>
      <Toggle id="centre" label={t('seq.insp.centre')} checked={target.centre_on_start !== false} disabled={off} why={status?.solver && !status.solver.ready ? t('plan.why.no_solver') : null} onChange={(v) => edit((x) => { x.centre_on_start = v })} />
      <Num id="angle" label={t('seq.insp.angle')} nullable min={0} max={360} value={angle} disabled={off} onSet={(v) => edit((x) => { x.framing = { ...(x.framing ?? {}), angle_deg: v } })} />
      <Toggle id="af_start" label={t('seq.insp.autofocus_start')} checked={target.autofocus?.at_start === true} disabled={off} why={noFocuser} onChange={(v) => edit((x) => { x.autofocus = { ...(x.autofocus ?? {}), at_start: v } })} />
      <div className="insp-grid">
        <Sel id="order" label={t('seq.insp.order')} value={target.order ?? 'in_turn'} disabled={off} options={[{ value: 'in_turn', label: t('seq.insp.order_turn') }, { value: 'one_after_another', label: t('seq.node.one_after_another') }]} onChange={(v) => edit((x) => { x.order = v })} />
        <Num id="rounds" label={t('seq.insp.rounds')} integer min={1} max={100} value={target.rounds ?? 1} disabled={off} onSet={(v) => edit((x) => { x.rounds = v ?? 1 })} />
      </div>
      {block && i >= 0 && (
        <>
          <Toggle id="block_on" label={t('seq.insp.block_on', { filter: block.filter || t('seq.night.no_filter') })} checked={block.enabled !== false} disabled={off} onChange={(v) => setBlock({ enabled: v })} />
          <div className="insp-grid">
            <Num key={`o-${block.id}`} id="offset" label={t('seq.insp.offset')} nullable min={0} max={100000} value={block.offset ?? null} disabled={off} onSet={(v) => setBlock({ offset: v })} />
            <Sel id="bin" label={t('seq.insp.bin')} value={String(block.bin ?? 1)} disabled={off} options={[...new Set([1, 2, 3, 4, block.bin ?? 1, ...(status?.camera?.binning_modes ?? [])])].sort((a, b) => a - b).map((v) => ({ value: String(v), label: String(v) }))} onChange={(v) => setBlock({ bin: Number(v) })} />
          </div>
        </>
      )}
      <div className="insp-grid">
        <Sel id="on_error" label={t('seq.insp.on_error')} value={fail.then ?? ''} disabled={off} options={[{ value: '', label: t('seq.insp.err_default') }, ...(['skip_to_end', 'skip_target', 'wait'] as const).map((v) => ({ value: v, label: t(`seq.insp.err_${v}`) }))]} onChange={(v) => setFail({ then: v })} />
        <Num id="attempts" label={t('seq.insp.attempts')} nullable integer min={1} max={5} value={fail.attempts ?? null} placeholder={String(def.attempts ?? 1)} disabled={off} onSet={(v) => setFail({ attempts: v ?? undefined })} />
        <Num id="retry" label={t('seq.insp.retry')} nullable min={0} max={3600} value={fail.retry_delay_s ?? null} placeholder={String(def.retry_delay_s ?? 60)} disabled={off} onSet={(v) => setFail({ retry_delay_s: v ?? undefined })} />
      </div>
      <div data-testid="insp-field-note">
        <Field label={t('seq.insp.note')}>{(id) => <input key={`${target.id}-${target.note ?? ''}`} id={id} type="text" maxLength={200} defaultValue={target.note ?? ''} disabled={off} data-testid="plan-card-note"
          onBlur={(e) => { const v = e.currentTarget.value; if (v !== (target.note ?? '')) edit((x) => { x.note = v }) }} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />}</Field>
      </div>
      <p className="hint-text" data-testid="ds-af-note">{t('plan.autofocus_note')}</p>
      <Centre status={status} idle={idle} still={!!status?.camera?.manual_exposure} />
    </details>
  )
}

/** A target's Inspector (approved 2026-12-23, sequencer pages 04, 05 and 10). */
export function TargetPane({ c, doc, target, number, blockId, off, check, edit }: { c: PanelCtx; doc: PlanDoc; target: PlanTargetDoc; number: number; blockId: string | null; off: boolean; check: CheckDoc | null; edit: (m: (f: PlanForm) => void) => void }) {
  const status = c.status
  const card = useCard(target.object.id)
  const info = checkTarget(check, target.id)
  const v = card && card.s === 'ok' ? card.a.visibility : null
  const nowS = status?.server_time_unix_ms ? status.server_time_unix_ms / 1000 : null
  const own = (m: (x: PlanTargetDoc) => void) => edit((f) => { const x = f.targets.find((y) => y.id === target.id); if (x) m(x) })
  const blocks = target.blocks ?? []
  const block = blocks.find((b) => b.id === blockId) ?? blocks[0] ?? null
  const catalogue = target.object.id.startsWith('dso:') ? target.object.id.slice(4) : null
  return (
    <div className="tform" data-testid="insp-target">
      <p className="insp-who" data-testid="insp-title"><TargetDisc n={number} /><b>{target.object.name}</b>{catalogue && catalogue !== target.object.name && <span>{catalogue}</span>}</p>
      {v && <Curve v={v} maxAlt={target.constraints?.max_alt_deg ?? null} minAlt={target.constraints?.min_alt_deg ?? v.limit_deg} band={info?.start && info.end ? [info.start.t, info.end.t] : null} startAt={target.start?.rule === 'at_time' && info?.start ? info.start.t : null} nowS={nowS} tz={status?.server_tz?.name} />}
      <LimitLine check={check} target={target} testid="insp-limit" />
      <Issues issues={checkIssues(check, target.id)} testid="insp-why-issues" />
      <Presets status={status} target={target} off={off} edit={own} />
      <Filters c={c} doc={doc} target={target} selected={block} off={off} edit={own} />
      <PanelsBlock c={c} target={target} check={info} off={off} edit={own} goal={block ? <Goal doc={doc} status={status} target={target} block={block} off={off} edit={own} /> : null} />
      <StartEnd key={target.id} target={target} off={off} edit={own} />
      <Advanced c={c} doc={doc} target={target} block={block} off={off} edit={own} />
    </div>
  )
}
