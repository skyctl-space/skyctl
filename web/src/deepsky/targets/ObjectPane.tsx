import { useEffect } from 'react'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { t } from '../../i18n'
import { goTo } from '../../shell/route'
import { setSelection, useSelection } from '../../shell/selection'
import { openSettings } from '../../boxsettings/route'
import { useNight } from '../plan/Tonight'
import { WhereToLook } from '../../sky/WhereToLook'
import { AddToList } from '../../sky/AddToList'
import { GotoFoot } from '../../sky/GotoFoot'
import { fieldRect } from '../../sky/mapLogic'
import { ProblemNote, clock, goReason, kindWord, useCard } from '../../sky/skyCard'
import type { SkyObject } from '../../sky/skyApi'
import { checkTarget, selectTarget, showPlans, useCheck, usePlans } from '../plan/api'
import { Conflict } from '../plan/PlanTargets'
import { PlanActions } from '../plan/PlanActions'
import { Curve } from '../plan/Curve'
import { selectNode } from '../sequence/model'
import { altAz, stretchName, useHorizon } from '../limits/horizon'
import { TargetDisc } from '../TargetDisc'
import { LiveStackFromMap } from '../capture/LiveStackFromMap'
import { freeOf, longest, overlap, spansAbove } from './data'
import { hours } from './words'
import { AddElsewhere } from '../../fleet/AddElsewhere'
import { useOtherScopes } from '../../fleet/nights'
import { scopeName } from '../../fleet/scopeName'
import './targets.css'

/** The object beside the list and the sky (`ds.object`): your sensor's rectangle on the object, tonight's altitude, when it fits, *Add to the night* and *Frame it*. */
function Thumb({ o, field }: { o: SkyObject; field: { w: number; h: number } | null }) {
  const major = o.size_arcmin ? o.size_arcmin[0] / 60 : null
  const minor = o.size_arcmin ? (o.size_arcmin[1] ?? o.size_arcmin[0]) / 60 : null
  const span = Math.max(major ?? 0.5, field ? field.w : 0.5, field ? field.h * 2 : 0.5) * 1.35
  const W = 320, H = 150, k = W / span
  const share = major && field ? major / Math.min(field.w, field.h) : null
  return (
    <figure className="ob-thumb" data-testid="object-thumb">
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={t('targets.thumb')} preserveAspectRatio="xMidYMid slice">
        {major && minor && <ellipse className="ob-thumb-obj" cx={W / 2} cy={H / 2} rx={(major * k) / 2} ry={(minor * k) / 2} transform={`rotate(${-((o.pa_deg ?? 90) - 90)} ${W / 2} ${H / 2})`} />}
        {field && <rect className="ob-thumb-field" x={W / 2 - (field.w * k) / 2} y={H / 2 - (field.h * k) / 2} width={field.w * k} height={field.h * k} />}
      </svg>
      <figcaption>{field ? t('targets.your_field', { w: field.w.toFixed(1), h: field.h.toFixed(1) }) : t('targets.no_field')}{share != null && ` · ${t('targets.fills', { pct: String(Math.round(share * 100)) })}`}</figcaption>
    </figure>
  )
}

export function ObjectBody({ c }: { c: PanelCtx }) {
  const [selected, select] = useSelection('plan')
  const card = useCard(selected)
  const p = usePlans()
  const recording = !!c.status && c.status.capture.state !== 'idle'
  const check = useCheck(recording)
  const [night] = useNight(p.doc?.night ?? null, recording)
  useEffect(() => { showPlans() }, [])
  const horizon = useHorizon().points
  const scopes = useOtherScopes(!!c.status?.fleet && !c.phone)
  if (!selected) return <p className="hint-text sky-empty" data-testid="plan-card-empty">{t('targets.pick')}</p>
  if (!card || card.s === 'loading') return <p className="hint-text sky-empty" role="status">{t('sky.loading')}</p>
  if (card.s === 'problem') return <><ProblemNote p={card.problem} id={selected} /><div className="btnrow"><button type="button" onClick={() => select(null)}>{t('sky.back_to_search')}</button></div></>
  const o = card.a.object, v = card.a.visibility
  const tz = c.status?.server_tz?.name
  const doc = p.doc
  const idx = doc ? doc.form.targets.findIndex((x) => x.object.id === o.id) : -1
  const x = doc && idx >= 0 ? doc.form.targets[idx] : null
  const info = x ? checkTarget(check, x.id) : null
  const limit = (x?.constraints?.min_alt_deg as number | undefined) ?? v?.limit_deg ?? 30
  const field = fieldRect(c.status)
  const above = spansAbove(v?.curve, limit, x?.constraints?.max_alt_deg as number | undefined)
  const up = longest(above)
  const n = night.kind === 'night' ? night.night : null
  const dark = n ? n.dark.map((d) => ({ a: d.start.t, b: d.end.t })) : []
  const free = freeOf(dark, (check?.targets ?? []).filter((y) => y.start && y.end).map((y) => ({ a: y.start!.t, b: y.end!.t })))
  const fit = longest(free.flatMap((f) => overlap(above, [f])))
  const last = (check?.targets ?? []).filter((y) => y.end && (!fit || y.end.t <= fit.a + 60)).slice(-1)[0]
  const lastName = last ? doc?.form.targets.find((y) => y.id === last.id)?.object.name : null
  const others = o.names.filter((s) => s !== o.name).slice(0, 2)
  const nowS = c.status?.server_time_unix_ms ? c.status.server_time_unix_ms / 1000 : null
  // the first stretch of tonight's dark the ground takes, of the hours above the lowest altitude
  const horizonFact = (() => {
    if (!horizon.length || !v || o.ra_hours == null || o.dec_deg == null) return null
    const bare = longest(spansAbove(v.curve?.map(([at, alt]) => [at, alt] as [number, number]), limit).flatMap((s) => overlap([s], dark)))
    const seen = longest(overlap(above, dark))
    if (!bare) return null
    // a computer you manage does not tell its place to this page, so there the stretch is only called the horizon
    const site = c.status?.site
    const stretch = (at: number) => (site ? stretchName(horizon, altAz(o.ra_hours!, o.dec_deg!, site.latitude, site.longitude, at).az) : null) ?? t('limits.horizon_word')
    if (!seen) return t('limits.fact_all', { stretch: stretch((bare.a + bare.b) / 2) })
    if (seen.a - bare.a >= 600) return t('limits.fact_until', { stretch: stretch(bare.a), time: clock(seen.a, tz) })
    if (bare.b - seen.b >= 600) return t('limits.fact_from', { stretch: stretch(seen.b + 60), time: clock(seen.b, tz) })
    return null
  })()
  const openNight = () => { if (x) { selectTarget(x.id); selectNode(x.id) } goTo('#/sequence') }
  return (
    <div className="ob" data-testid="plan-card" data-in-plan={x ? '' : undefined}>
      <Conflict />
      <h3 className="ob-name" data-testid="object-name">{o.name} <small>{others.length ? others.join(' · ') : kindWord(o.kind)}</small></h3>
      <Thumb o={o} field={field} />
      <WhereToLook o={o} vis={v} status={c.status} />
      {v && <Curve v={v} maxAlt={x?.constraints?.max_alt_deg ?? null} minAlt={limit} band={info?.start && info.end ? [info.start.t, info.end.t] : null} startAt={null} nowS={nowS} tz={tz} />}
      {v && (
        <dl className="ob-facts" data-testid="object-facts">
          <dt>{t('targets.fact_tonight')}</dt><dd>{up ? t('targets.above', { alt: String(Math.round(limit)), a: clock(up.a, tz), b: clock(up.b, tz) }) : t('targets.never_above', { alt: String(Math.round(limit)) })}</dd>
          {horizonFact && <><dt>{t('limits.title')}</dt><dd data-testid="object-horizon">{horizonFact}</dd></>}
          <dt>{t('targets.moon')}</dt><dd>{n ? t('targets.moon_away', { sep: String(Math.round(v.moon.separation_deg)), pct: String(Math.round(n.moon.illuminated * 100)) }) : t('targets.sep', { sep: String(Math.round(v.moon.separation_deg)) })}</dd>
          {!x && <><dt>{t('targets.fact_fits')}</dt><dd>{fit ? (lastName ? t('targets.fits_after', { target: lastName, a: clock(fit.a, tz), b: clock(fit.b, tz) }) : t('targets.fits_window', { a: clock(fit.a, tz), b: clock(fit.b, tz), time: hours(fit.b - fit.a) })) : t('targets.no_room')}</dd></>}
        </dl>
      )}
      {x && doc && (
        <p className="ob-in" data-testid="plan-card-in"><TargetDisc n={idx + 1} hidden /><span data-testid="plan-card-position">{t('plan.card.target_of', { n: idx + 1, total: doc.form.targets.length, plan: doc.name })}{x.enabled === false ? ` ${t('plan.card.off')}` : ''}{info?.start && info.end ? ` ${t('plan.list.window', { start: clock(info.start.t, tz), end: clock(info.end.t, tz) })}` : ''}</span></p>
      )}
      <div className={`btnrow ob-actions${scopes.length ? ' ob-multi' : ''}`}>
        {x ? <button type="button" data-testid="plan-edit-seq" onClick={openNight}>{t('plan.card.edit_seq')}</button> : <PlanActions id={o.id} name={o.name} phone={c.phone} addOnly addLabel={scopes.length && scopeName() ? t('fleet.add_named_night', { name: scopeName()! }) : undefined} />}
        <button type="button" data-testid="ds-to-frame" disabled={c.phone} onClick={() => { setSelection('frame', o.id); goTo('#/frame') }}>{t('targets.frame_it')}</button>
        <AddElsewhere id={o.id} name={o.name} others={scopes} />
      </div>
      {!x && <p className="hint-text" data-testid="object-add-note">{t('targets.add_note')}</p>}
      <LiveStackFromMap o={o} status={c.status} phone={c.phone} />
      {!c.phone && (
        <details className="ob-more" data-testid="object-more">
          <summary>{t('targets.more')}</summary>
          <AddToList id={o.id} name={o.name} />
          <GotoFoot plain id={o.id} name={o.name} why={goReason(c.status, v, o.name, tz)} status={c.status} vis={v} toAim={() => goTo('#/equipment')} openSite={() => openSettings('site')} />
        </details>
      )}
    </div>
  )
}

export const objectPane: Partial<PanelSpec> = {
  data: { status: ['mount.*', 'camera.*', 'capture.state', 'goto', 'site', 'optics.*', 'plan_run'] },
  actions: [
    { id: 'targets', route: 'POST /api/plans/{id}/targets', tag: 'settings', confirm: 'none' },
    { id: 'goto', route: 'POST /api/mount/goto', tag: 'moves', confirm: 'inline' },
  ],
  render: (c) => <ObjectBody c={c} />,
}
