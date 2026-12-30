import { useState } from 'react'
import { ErrorLine, Switch, ToneIcon } from '../../components/ui'
import { useStorage } from '../../components/Storage'
import type { Status } from '../../api'
import { serverTime } from '../../timeofday'
import { hm } from '../sequence/model'
import { issueText } from './PlanTargets'
import { t } from '../../i18n'
import { keyProblemText, managed, useKeyProblem } from '../../fleet/managed'
import { scopeName } from '../../fleet/scopeName'
import type { PanelCtx } from '../../shell/types'
import { useCheck, usePlans, type CheckDoc, type PlanDoc } from './api'
import { coolTarget, planSize, startPlanRun, startWhy, type Preauth } from './run'

/** What the run will do, in rows: the plan, what is expected, the room on the drive, what moves; and the first warning. */
function Plain({ status, doc, check, cooling }: { status: Status | null; doc: PlanDoc; check: CheckDoc | null; cooling: boolean }) {
  const { data: storage } = useStorage()
  const size = planSize(doc)
  const placed = (check?.targets ?? []).filter((x) => x.start && x.end)
  const from = placed.length ? placed.reduce((a, x) => (x.start!.t < a.t ? x.start! : a), placed[0].start!) : null
  const to = placed.length ? placed.reduce((a, x) => (x.end!.t > a.t ? x.end! : a), placed[0].end!) : null
  const cam = status?.camera, cur = storage?.current
  const room = cam && cur?.free != null && cam.width * cam.height > 0 ? Math.floor(Math.max(0, cur.free - (cur.reserve_bytes ?? 0)) / (cam.width * cam.height * (cam.bits > 8 ? 2 : 1))) : null
  const cool = cooling ? coolTarget(doc, status) : null
  const cooler = status?.camera?.cooler
  const temp = cooler?.temp_c ?? status?.camera?.temperature_c
  const warm = !!cooler?.available && cool == null && !cooler.on && temp != null
  const then = doc.form.end?.then ?? 'none'
  const on = doc.form.targets.filter((x) => x.enabled !== false)
  const angles = [...new Set(on.map((x) => x.framing?.angle_deg).filter((x): x is number => x != null))]
  const flips = (check?.timeline ?? []).filter((l) => l.kind === 'flip').map((l) => serverTime(l.t_local))
  const moves = [
    on.some((x) => x.centre_on_start !== false) ? t('plan.run.ask.moves_centre') : t('plan.run.ask.moves_goto'),
    status?.rotator && angles.length ? t('plan.run.ask.moves_rotator', { angles: angles.map((a) => `${a}\u00b0`).join(', ') }) : null,
    flips.length ? t('plan.run.ask.moves_flips', { times: flips.join(', ') }) : null,
    then === 'park' ? t('plan.run.ask.end_park') : then === 'home' ? t('plan.run.ask.end_home') : t('plan.run.ask.end_none'),
    // the plan's "switch off at the end": said where it happens, and where a start from here never does it (ADR 0093)
    !doc.form.end?.power_off ? null : managed ? t('fleet.start_no_power_off', { name: managed.name })
      : (then === 'park' || then === 'home') && status?.power_off_available ? t('plan.run.ask.end_power_off') : null,
  ].filter(Boolean).join(' ')
  const warn = check?.warnings ?? []
  return (
    <>
      <dl className="ds-facts plan-run-facts" data-testid="plan-start-ask-list">
        <dt>{t('plan.run.ask.row_plan')}</dt><dd>{doc.name} {'\u00b7'} {t('plan.run.ask.targets', { count: size.targets })}{from && to ? ` \u00b7 ${t('plan.list.window', { start: serverTime(from.t_local), end: serverTime(to.t_local) })}` : ''}</dd>
        <dt>{t('plan.run.ask.row_expected')}</dt><dd>{t('plan.run.ask.frames', { count: size.frames })}{check ? `, ${t('plan.run.ask.light', hm(check.totals.exposure_s))}` : ''}{check?.dark ? `. ${t('plan.run.ask.dawn', { time: serverTime(check.dark.end.t_local) })}` : ''}</dd>
        <dt>{t('plan.run.ask.row_room')}</dt><dd data-testid="plan-start-room">{room == null ? t('plan.run.ask.room_unknown') : t('plan.run.ask.room', { count: room })}</dd>
        <dt>{t('plan.run.ask.row_moves')}</dt><dd>{moves}</dd>
      </dl>
      <p className="hint-text">{cool != null ? t('plan.run.ask.cools', { target_c: cool }) : t('plan.run.ask.no_cooling')}{doc.form.end?.warm_min != null ? ` ${t('plan.run.ask.end_warm', { minutes: doc.form.end.warm_min })}` : doc.form.end?.cooler_off !== false && (cool != null || cooler?.on) ? ` ${t('plan.run.ask.end_cooler_off')}` : ''}</p>
      {warm && <p className="plan-run-warn" data-testid="plan-start-warm"><ToneIcon tone="warn" size={14} /> {t('plan.run.ask.warm', { temp: String(Math.round(temp)) })}</p>}
      {warn.length > 0 && <p className="plan-run-warn" data-testid="plan-start-warn"><ToneIcon tone="warn" size={14} /> {t('seq.night.warnings', { count: warn.length })}: {issueText(warn[0])}</p>}
    </>
  )
}

/** The Start choice (unattended-nights.md): what the box may do by itself if the night is interrupted and nobody answers. *Wait for me* is shown selected every time. */
function Choice({ value, onChange }: { value: Preauth; onChange: (v: Preauth) => void }) {
  const opts: { id: Preauth; label: string; hint: string }[] = [
    { id: 'wait_for_me', label: t('plan.run.choice.wait'), hint: t('plan.run.choice.wait_hint') },
    { id: 'go_back_to_the_plan', label: t('plan.run.choice.go_back'), hint: t('plan.run.choice.go_back_hint') },
  ]
  return (
    <fieldset className="plan-run-choice" data-testid="plan-start-choice">
      <legend>{t('plan.run.choice.title')}</legend>
      {opts.map((o) => (
        <label key={o.id} className="plan-run-choice-opt">
          <input type="radio" name="plan-start-preauth" value={o.id} checked={value === o.id} data-testid={`plan-start-choice-${o.id}`} onChange={() => onChange(o.id)} />
          <span><strong>{o.label}</strong><br /><span className="hint-text">{o.hint}</span></span>
        </label>
      ))}
    </fieldset>
  )
}

/**
 * Start of the plan: asks first (it moves the mount), greyed with its reason. The sentence under the button is the reason, always visible (a phone shows status only: no button there).
 * Stop is the run bar's Abort, which is never greyed while a run goes.
 */
export function PlanStart({ c, bar = false }: { c: PanelCtx; bar?: boolean }) {
  const p = usePlans()
  const status = c.status
  const check = useCheck(!!status && status.capture.state !== 'idle')
  const [asking, setAsking] = useState(false)
  const [busy, setBusy] = useState(false)
  const [preauth, setPreauth] = useState<Preauth>('wait_for_me')
  const [err, setErr] = useState<string | null>(null)
  const [unpark, setUnpark] = useState(true)
  const [cooling, setCooling] = useState(true)
  const keyWhy = keyProblemText(useKeyProblem())
  if (c.phone) return null
  const parked = status?.mount?.park === 'parked'
  const why = keyWhy ?? startWhy(status, p.doc, p.running, check)
  const doc = p.doc
  const open = () => { setPreauth('wait_for_me'); setUnpark(true); setCooling(true); setAsking(true) }
  const coolTo = doc && status?.camera?.cooler?.available ? coolTarget(doc, status) : null
  // with several boxes, Start says whose night it is (ADR 0093)
  const box = scopeName()
  const title = box ? t('fleet.start_title', { name: box }) : t('plan.run.ask.title')
  const sheet = asking && doc ? (
      <div className={bar ? 'tform-needs runbar-sheet plan-start-sheet' : 'tform-needs plan-start-sheet'} role="alertdialog" aria-label={title} data-testid="plan-start-ask">
        <p><b>{title}</b></p>
        {managed && <p className="plan-run-warn" data-testid="plan-start-box-named">{t('fleet.start_where', { name: managed.name })}</p>}
        <Plain status={status} doc={doc} check={check} cooling={cooling} />
        {coolTo != null && <Switch label={t('plan.run.ask.cool_switch', { target_c: coolTo })} checked={cooling} onChange={setCooling} />}
        {parked && <Switch label={t('plan.run.ask.unpark')} checked={unpark} onChange={setUnpark} />}
        <Choice value={preauth} onChange={setPreauth} />
        {parked && !unpark && <p className="hint-text" data-why="" id="plan-start-parked">{t('plan.run.why.parked')}</p>}
        <div className="btnrow">
          <button type="button" autoFocus data-testid="plan-start-cancel" onClick={() => { setAsking(false); setErr(null); setPreauth('wait_for_me') }}>{t('plan.run.ask.cancel')}</button>
          <button type="button" className="primary" data-testid="plan-start-yes" disabled={busy || (parked && !unpark)} aria-describedby={parked && !unpark ? 'plan-start-parked' : undefined} onClick={() => {
            setBusy(true); setErr(null)
            startPlanRun(doc.id, preauth, parked && unpark, cooling).then(() => { setAsking(false); setPreauth('wait_for_me') }, (e: Error) => setErr(e.message)).finally(() => setBusy(false))
          }}>{box ? t('fleet.start_named', { name: box }) : t('plan.run.ask.yes')}</button>
        </div>
        <ErrorLine error={err} />
      </div>
  ) : null
  // one filled button at a time: while the sheet asks, its Start is the filled one
  const button = <button type="button" className={bar ? (asking ? 'rescue' : 'primary rescue') : 'primary rescue minor'} data-testid="plan-start" disabled={!!why} aria-describedby={why ? 'plan-start-why' : undefined} onClick={open}>{box ? t('fleet.start_named', { name: box }) : t('plan.run.start')}</button>
  // the run bar: the reason (or what Start will run) is the bar's one sentence, the button follows it
  if (bar) {
    const size = doc ? planSize(doc) : null
    return (
      <>
        {sheet}
        {why ? <p className="runbar-text hint-text" id="plan-start-why" data-why="" data-testid="plan-start-why">{why}</p>
          : <p className="runbar-text" role="status" data-testid="runbar-text">{size ? t('plan.run.ask.size', { count: size.targets, frames: size.frames }) : ''}</p>}
        {button}
      </>
    )
  }
  return (
    <div className="plan-start" data-testid="plan-start-box">
      {sheet}
      {button}
      {why && <p className="hint-text" id="plan-start-why" data-why="" data-testid="plan-start-why">{why}</p>}
    </div>
  )
}
