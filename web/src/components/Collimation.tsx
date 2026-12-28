import { useEffect, useState } from 'react'
import { api, type Collimation as Coll, type Status } from '../api'
import { guessType, isBuiltin } from '../drawing/builtins'
import { openCard } from '../pictureCard'
import { isSun, profileOf } from '../profile'
import { t } from '../i18n'
import { useSetting } from '../settings'
import { formatTime } from '../timeofday'
import { Disclosure, ErrorLine, useAction } from './ui'
import type { OpticalSetup } from './OpticalSetups'

/**
 * Collimation (issue #562, docs/project/collimation-aid-design-2026-12-28.md): a row of the Focus tab. Idle it is a closed row with a start button; while it runs it is the panel
 * of the mockups c01 to c06 (docs/project/mockups-collimation-2026-12-28/): the instruction is the biggest thing on the tab, the averaged ring is on the picture
 * (`CollimOverlay.tsx`), and everything the person reads comes from the server's numbers and codes through keys.
 */
export type Telescope = 'newtonian' | 'sct' | 'refractor' | 'maksutov' | 'rc' | 'other'
const TYPES: Telescope[] = ['newtonian', 'sct', 'rc', 'maksutov', 'refractor', 'other']

/**
 * The type of the telescope in the active optical setup: the setup's drawing type when it has one, else guessed from its name, aperture and focal length (a Ritchey-Chretien is
 * told from its name). A guessed type is asked about once per setup before anything is taught (owner, 2026-12-28): `confirmed` says it was.
 */
export function useTelescope(status: Status | null): { type: Telescope; setup: string | null; guessed: boolean; confirmed: boolean; confirm: (t: Telescope) => void; change: () => void } {
  const [list, setList] = useState<OpticalSetup[]>([])
  const [kept, setKept] = useSetting<Record<string, string>>('collim.types', {})
  const active = status?.optics?.setup?.active ?? null
  useEffect(() => {
    let live = true
    api<{ setups: OpticalSetup[] }>('GET', '/optics/setups').then((r) => { if (live) setList(r.setups) }).catch(() => {})
    return () => { live = false }
  }, [active])
  const s = list.find((x) => x.name === active)
  const named = s && isBuiltin(s.drawing_type) ? (s.drawing_type as Telescope) : null
  const focal = s?.focal_length_mm ?? status?.optics?.effective_focal_mm ?? null
  const rc = !named && /ritchey|\brc ?[0-9]|\brc\b|\brcos\b/i.test(s?.name ?? '')
  const guess: Telescope = named ?? (rc ? 'rc' : (s ? guessType(s.name, s.aperture_mm, focal) : guessType('', null, focal)) as Telescope)
  const key = active ?? ''
  const mine = kept[key] as Telescope | undefined
  return {
    type: named ?? mine ?? guess, setup: active, guessed: !named, confirmed: !!named || !!mine,
    confirm: (t) => setKept({ ...kept, [key]: t }), change: () => { const n = { ...kept }; delete n[key]; setKept(n) },
  }
}

export const typeWord = (k: string) => t(`collimation.type.${k}`)
const adjustsWord = (a: string) => t(`collimation.adjusts.${a}`)

/** Why the row cannot start now, or null. */
export function whyNot(status: Status | null): string | null {
  if (!status?.camera) return t('collimation.why_no_camera')
  if (isSun(profileOf(status))) return t('collimation.why_sun')
  if (status.capture.state !== 'idle') return t('collimation.why_recording')
  if (status.camera.manual_exposure) return t('collimation.why_still')
  if (status.focuser?.autofocus?.state === 'running') return t('collimation.why_focus_busy')
  return null
}

const amountWord = (q: number) => {
  const a = Math.abs(q)
  return a === 0.25 ? t('collimation.amount.sixteenth') : a === 0.5 ? t('collimation.amount.eighth') : a === 1 ? t('collimation.amount.quarter') : a === 2 ? t('collimation.amount.half') : t('collimation.amount.many', { n: a })
}
const dirWords = (l: { dir: string[] }) => (l.dir.length > 1 ? t('collimation.dir_two', { main: t(`collimation.dir.${l.dir[0]}`), minor: t(`collimation.dir.${l.dir[1]}`) }) : l.dir.length ? t(`collimation.dir.${l.dir[0]}`) : '')
const pct = (v: number) => v.toFixed(1)

/** The row of the Focus tab: closed with a summary while nothing runs, the panel while it does. */
export function CollimationRow({ status }: { status: Status | null }) {
  const c = status?.collimation ?? null
  if (c) return <CollimPanel c={c} status={status!} />
  return <CollimIdle status={status} />
}

function CollimIdle({ status }: { status: Status | null }) {
  const tel = useTelescope(status)
  const { type, setup } = tel
  const [pick, setPick] = useState<Telescope | null>(null)
  const { err, busy, run } = useAction()
  const saved = status?.collimation_saved ?? null
  const why = whyNot(status) ?? (tel.confirmed ? null : t('collimation.why_confirm'))
  const tw = typeWord(type)
  const summary = saved?.learned_unix
    ? (saved.last_pct != null ? t('collimation.row_saved', { type: tw, date: new Date(saved.learned_unix * 1000).toLocaleDateString(undefined, { month: 'short', day: 'numeric' }), pct: pct(saved.last_pct) }) : t('collimation.row_saved_nolast', { type: tw, date: new Date(saved.learned_unix * 1000).toLocaleDateString(undefined, { month: 'short', day: 'numeric' }) }))
    : type === 'newtonian' || type === 'sct' ? t('collimation.row_untaught', { type: tw, adjusts: adjustsWord(type === 'sct' ? 'secondary' : 'primary') }) : t('collimation.row_measure_only', { type: tw })
  return (
    <Disclosure tour="collimation" title={t('collimation.row')} summary={why ? t('collimation.row_off') : summary}>
      <div className="coll-idle" data-testid="collimation-row">
        <p className="hint-text">{t('collimation.intro', { min: 100, max: 160 })}</p>
        {!tel.confirmed ? (
          <div className="coll-confirm" data-testid="collimation-confirm">
            <p className="coll-q">{t('collimation.confirm_q', { type: typeWord(pick ?? type) })}</p>
            <div className="seg" role="radiogroup" aria-label={t('collimation.confirm_label')}>
              {TYPES.map((k) => <button type="button" role="radio" aria-checked={(pick ?? type) === k} className={(pick ?? type) === k ? 'on' : ''} key={k} data-type={k} onClick={() => setPick(k)}>{typeWord(k)}</button>)}
            </div>
            <button type="button" data-testid="collimation-confirm-yes" onClick={() => tel.confirm(pick ?? type)}>{t('collimation.confirm_yes', { type: typeWord(pick ?? type) })}</button>
          </div>
        ) : tel.guessed ? (
          <p className="hint-text" data-testid="collimation-type">{t('collimation.type_line', { type: tw })} <button type="button" className="small" onClick={() => { setPick(null); tel.change() }}>{t('collimation.type_change')}</button></p>
        ) : null}
        <button type="button" className="primary" data-testid="collimation-start" disabled={!!why || busy} aria-describedby={why ? 'coll-why' : undefined}
          onClick={() => run(() => api('POST', '/collimation/start', { telescope: type }))}>{t('collimation.start')}</button>
        {why && <p className="hint-text gate-why" id="coll-why" role="note" data-testid="collimation-why">{why}</p>}
        {!why && <p className="hint-text">{t('collimation.start_hint', { setup: setup ?? t('collimation.no_setup'), type: tw })}</p>}
        <ErrorLine error={err} />
      </div>
    </Disclosure>
  )
}

/** The drawing of the tube end as the person sees it (mockup `tube()`): a Newtonian's primary cell from behind, or an SCT's front, with the three knobs and the one to turn. */
export function TubeEnd({ kind, hot, turn, size = 96, marked = true, arrow, guess }: { kind: 'newtonian' | 'sct'; hot?: string | null; turn?: number; size?: number; marked?: boolean; arrow?: number | null; guess?: boolean }) {
  const c = 50, Rt = 46
  const newt = kind === 'newtonian'
  const knobs: Record<string, number> = { A: -90, B: 30, C: 150 }
  const kr = newt ? 28 : 11, kd = newt ? 11 : 4.5
  const rad = (d: number) => (d * Math.PI) / 180
  const st = (v: string) => ({ stroke: v }), fl = (v: string) => ({ fill: v })
  return (
    <svg className="coll-tube" viewBox="0 0 100 100" style={{ width: size, height: size }} aria-hidden="true" data-testid="collimation-tube" data-hot={hot ?? ''}>
      <circle cx={c} cy={c} r={Rt} style={{ ...fl('var(--surface)'), ...st('var(--muted)') }} strokeWidth="1.5" />
      {newt ? <circle cx={c} cy={c} r={34} fill="none" style={st('var(--faint)')} strokeWidth="1" /> : <circle cx={c} cy={c} r={17} style={{ ...fl('var(--raised)'), ...st('var(--muted)') }} strokeWidth="1.2" />}
      {newt && [-30, 90, 210].map((a) => <circle key={a} cx={c + 28 * Math.cos(rad(a))} cy={c + 28 * Math.sin(rad(a))} r={3.5} fill="none" style={st('var(--faint)')} strokeWidth="1" />)}
      {Object.entries(knobs).map(([k, a]) => {
        const x = c + kr * Math.cos(rad(a)), y = c + kr * Math.sin(rad(a))
        const on = k === hot
        const lx = newt ? x : c + (kr + kd + 10) * Math.cos(rad(a)), ly = (newt ? y + 4.5 : c + (kr + kd + 10) * Math.sin(rad(a)) + 4)
        const r2 = kd + 4
        const [a0, a1] = (turn ?? 1) > 0 ? [-150, 60] : [60, -150]
        const p0 = [x + r2 * Math.cos(rad(a0)), y + r2 * Math.sin(rad(a0))], p1 = [x + r2 * Math.cos(rad(a1)), y + r2 * Math.sin(rad(a1))]
        return (
          <g key={k} data-knob={k}>
            <circle cx={x} cy={y} r={kd} style={{ ...fl(on ? 'var(--accent)' : 'var(--raised)'), ...st(on ? 'var(--accent)' : 'var(--control-line)') }} strokeWidth="1.5" />
            {marked && <text x={lx} y={ly} fontSize="13" fontWeight="800" textAnchor="middle" style={fl(on ? (newt ? '#0e0c0b' : 'var(--accent)') : 'var(--fg)')}>{k}</text>}
            {on && turn != null && (<>
              <path d={`M${p0[0].toFixed(1)} ${p0[1].toFixed(1)}A${r2} ${r2} 0 1 ${turn > 0 ? 1 : 0} ${p1[0].toFixed(1)} ${p1[1].toFixed(1)}`} fill="none" style={st('var(--accent)')} strokeWidth="2" />
              <circle cx={p1[0]} cy={p1[1]} r={2.6} style={fl('var(--accent)')} />
            </>)}
          </g>
        )
      })}
      {arrow != null && (() => {
        const ex = c + 30 * Math.cos(rad(arrow)), ey = c + 30 * Math.sin(rad(arrow))
        const col = guess ? 'var(--warn)' : 'var(--accent)'
        return <g data-testid="collimation-guess-arrow"><line x1={c} y1={c} x2={ex} y2={ey} style={st(col)} strokeWidth="3" strokeDasharray={guess ? '5 3' : undefined} /><circle cx={ex} cy={ey} r={4} style={fl(col)} /></g>
      })()}
    </svg>
  )
}

function Badge({ c }: { c: Coll }) {
  const g = c.learning.confidence
  const [text, tone] =
    c.phase === 'off_axis' ? [t('collimation.badge.paused'), 'warn']
    : c.flow === 'check' ? [t('collimation.badge.other_side'), 'live']
    : c.flow === 'done' || c.collimated ? [t('collimation.badge.collimated'), 'ok']
    : c.flow === 'measure_only' ? [t('collimation.badge.guess'), 'warn']
    : c.flow === 'teach' && c.teach?.kind === 'learned' ? [t('collimation.badge.learned'), 'ok']
    : c.flow === 'teach' && c.teach ? [t('collimation.badge.step', { n: c.teach.step, of: c.teach.of }), 'live']
    : c.flow === 'live' ? [g === 'good' ? t('collimation.badge.learned_good') : t('collimation.badge.learned'), 'ok']
    : [t('collimation.badge.measuring'), 'live']
  return <span className={`fo-badge ${tone}`} data-testid="collimation-badge">{text}</span>
}

function Spark({ c }: { c: Coll }) {
  const vals = c.history.map((h) => h.pct)
  if (vals.length < 2) return null
  const w = 118, h = 42, goal = c.goal_pct
  const hi = Math.max(...vals, goal * 2) * 1.05
  const X = (i: number) => 3 + (i * (w - 6)) / (vals.length - 1)
  const Y = (v: number) => h - 4 - (v / hi) * (h - 8)
  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="coll-spark" aria-hidden="true">
      <rect x="2" y={Y(goal)} width={w - 4} height={h - 4 - Y(goal)} style={{ fill: 'var(--ok)', opacity: 0.15 }} />
      <line x1="2" x2={w - 2} y1={Y(goal)} y2={Y(goal)} style={{ stroke: 'var(--ok)' }} strokeDasharray="3 3" />
      <polyline points={vals.map((v, i) => `${X(i).toFixed(1)},${Y(v).toFixed(1)}`).join(' ')} fill="none" style={{ stroke: 'var(--accent)' }} strokeWidth="1.8" />
      {c.history.map((p, i) => <circle key={i} cx={X(i)} cy={Y(p.pct)} r={2.4} style={{ fill: p.worse ? 'var(--warn)' : 'var(--accent)' }} />)}
    </svg>
  )
}

function Offset({ c, label }: { c: Coll; label?: string }) {
  const o = c.offset
  const dim = !o || o.greyed || c.phase === 'off_axis'
  return (
    <div className={`coll-offs ${dim ? 'dis' : ''}`} data-testid="collimation-offset">
      <div>
        <div className="n">{dim ? t('collimation.offset_none') : t('collimation.offset', { pct: pct(o!.pct), noise: c.noise_pct.toFixed(1) })}</div>
        <div className="v">{label ?? (c.phase === 'off_axis' ? t('collimation.offset_paused') : t('collimation.offset_what', { goal: c.goal_pct }))}</div>
      </div>
      <Spark c={c} />
    </div>
  )
}

function Box({ k, tone, children, testid }: { k: string; tone?: 'warn' | 'ok' | 'quiet'; children: React.ReactNode; testid?: string }) {
  return <div className={`coll-box ${tone ?? ''}`} data-testid={testid}><div className="k">{k}</div>{children}</div>
}

function Big({ big, sub, tube }: { big: string; sub?: React.ReactNode; tube?: React.ReactNode }) {
  return <div className="coll-turn">{tube}<div className="tx"><div className="big" data-testid="collimation-big">{big}</div>{sub && <div className="sub">{sub}</div>}</div></div>
}

function Fb({ tone, children, testid }: { tone?: 'ok' | 'warn'; children: React.ReactNode; testid?: string }) {
  return <p className={`coll-fb ${tone ?? ''}`} data-testid={testid}>{children}</p>
}

function Defocus({ c }: { c: Coll }) {
  const disc = c.disc_px ?? c.ring?.disc_px ?? 0
  const [lo, hi] = c.ring?.band ?? [100, 160]
  const scale = 250
  const w = c.warn
  const big = w === 'ring_size' ? t('collimation.ring_size') : w === 'defocus_less' || c.ring?.size === 'large' ? t('collimation.defocus_less') : w === 'soft' ? t('collimation.soft') : w === 'clipped' ? t('collimation.clipped') : w === 'no_shadow' ? t('collimation.no_shadow')
    : w === 'defocus_more' || c.ring?.size === 'small' || !c.ring ? t('collimation.defocus_more') : t('collimation.defocus_good')
  const good = !w && c.ring?.size === 'good'
  const sub = w === 'ring_size' ? t('collimation.ring_size_sub', { px: Math.round(disc), ref: Math.round(c.ref_disc_px ?? disc) }) : good ? t('collimation.defocus_good_sub', { disc: Math.round(disc), shadow: Math.round(c.ring!.shadow_px) })
    : w === 'soft' ? t('collimation.soft_sub') : w === 'clipped' ? t('collimation.clipped_sub') : w === 'no_shadow' ? t('collimation.no_shadow_sub')
    : t('collimation.defocus_sub', { px: Math.round(disc), min: lo, max: hi })
  return (
    <Box k={t('collimation.k_defocus')} tone={good ? undefined : 'warn'} testid="collimation-defocus">
      <Big big={big} sub={sub} />
      <div className="coll-band" aria-hidden="true"><div className="ok" style={{ left: `${(lo / scale) * 100}%`, right: `${100 - (hi / scale) * 100}%` }} /><div className="me" style={{ left: `${Math.min(99, (disc / scale) * 100)}%` }} /></div>
      <div style={{ height: 6 }} />
    </Box>
  )
}

function Learned({ c }: { c: Coll }) {
  return (
    <>
      {c.learning.letters.filter((l) => l.vector).map((l) => (
        <div className="coll-lrn" key={l.id} data-testid={`collimation-learned-${l.id}`}>
          <span className={`coll-scr ${l.predicted ? 'pred' : 'ok'}`}>{l.id}</span>
          <span>{l.predicted ? t('collimation.lrn_predicted', { dir: dirWords(l) }) : t('collimation.lrn_clockwise', { dir: dirWords(l) })}</span>
          <span className="r">{pct(l.mag_pct)} %</span>
        </div>
      ))}
    </>
  )
}

/** Measure only: the arrow in the picture is always right; the tube's arrow needs the angle the person gives, so it is drawn dashed and called a guess. */
function MeasureOnly({ c, type }: { c: Coll; type: Telescope }) {
  const [g, setG] = useSetting('collim.guess', { top: 'A', mirror: false })
  const o = c.offset
  const tube = type === 'sct' ? 'sct' : 'newtonian'
  const known = g.top !== '?' && !!o && o.pct > 0.2
  let arrow: number | null = null
  let toward = ''
  if (known && o) {
    // the way to push the shadow is back to the centre: against its offset; the picture's "up" is the knob chosen
    let th = (Math.atan2(-o.dy_pct, -o.dx_pct) * 180) / Math.PI
    if (g.mirror) th = 180 - th
    const knob = { A: -90, B: 30, C: 150 }[g.top as 'A' | 'B' | 'C']
    arrow = th + (knob + 90)
    const near = (['A', 'B', 'C'] as const).map((k) => ({ k, d: Math.abs((((arrow! - { A: -90, B: 30, C: 150 }[k]) % 360) + 540) % 360 - 180) })).sort((a, b) => a.d - b.d)[0]
    toward = near.k
  }
  const seg = (opts: string[], cur: string, on: (v: string) => void, label: string) => (
    <div className="coll-field"><span className="lb" id={`cg-${label}`}>{t(`collimation.guess_${label}`)}</span>
      <div className="seg" role="radiogroup" aria-labelledby={`cg-${label}`}>{opts.map((v) => <button type="button" role="radio" aria-checked={cur === v} className={cur === v ? 'on' : ''} key={v} onClick={() => on(v)}>{v === 'yes' ? t('collimation.yes') : v === 'no' ? t('collimation.no') : v}</button>)}</div></div>
  )
  return (
    <>
      <Box k={t('collimation.k_measure_only')} tone="quiet" testid="collimation-measure-only">
        <Big tube={<TubeEnd kind={tube} arrow={arrow} guess size={96} />}
          big={known ? t('collimation.move_toward', { screw: toward }) : t('collimation.move_unknown')}
          sub={o ? t('collimation.measure_only_sub', { pct: pct(o.pct) }) : undefined} />
      </Box>
      {seg(['A', 'B', 'C', '?'], g.top, (v) => setG({ ...g, top: v }), 'top')}
      {seg(['yes', 'no'], g.mirror ? 'yes' : 'no', (v) => setG({ ...g, mirror: v === 'yes' }), 'mirror')}
      <Offset c={c} />
    </>
  )
}

function Thumb({ s, label }: { s: { name: string; pct: number; at_unix: number }; label: string }) {
  const png = `/files/${s.name.replace(/\.fits$/, '.png')}`
  return <div data-testid={`collimation-${label}`}><img src={png} alt="" /><b>{pct(s.pct)} %</b>{t(`collimation.${label}_saved`, { time: formatTime(new Date(s.at_unix * 1000)) })}</div>
}

function CollimPanel({ c, status }: { c: Coll; status: Status }) {
  const { err, busy, run } = useAction()
  const post = (path: string, body?: unknown) => run(() => api('POST', `/collimation/${path}`, body))
  const teach = (step: string) => post('teach', { step })
  const type = c.telescope as Telescope
  const tube = type === 'sct' ? 'sct' : 'newtonian'
  const mount = !!status.mount
  const teachTurns = type === 'newtonian' ? 2 : 3
  const ready = c.learning.letters.filter((l) => l.vector).length >= 2
  const next = c.next
  const worse = c.last_turn?.worse
  const lt = c.last_turn
  const sub = c.setup ?? typeWord(type)

  const end = <button type="button" data-testid="collimation-end" disabled={busy} onClick={() => post('stop')}>{t('collimation.end')}</button>
  const save = <button type="button" data-testid="collimation-save" disabled={busy} onClick={() => post('save-ring')}>{t('collimation.save_ring')}</button>
  const action = (label: string, onClick: () => void, opts: { primary?: boolean; sub?: string; id?: string; off?: boolean } = {}) => (
    <button type="button" className={`${opts.primary ? 'primary' : ''} ${opts.sub ? 'fo-act' : ''}`} data-testid={opts.id} disabled={busy || opts.off} onClick={onClick}>{label}{opts.sub && <small>{opts.sub}</small>}</button>
  )

  let body: React.ReactNode
  if (c.phase === 'finding') {
    body = (<>
      <Box k={t('collimation.k_no_star')} tone="warn" testid="collimation-nostar"><Big big={t('collimation.no_star')} sub={t('collimation.no_star_sub')} /></Box>
      <div className="coll-row">{end}</div>
    </>)
  } else if (c.phase === 'off_axis' && c.star) {
    body = (<>
      <Box k={t('collimation.k_off_axis')} tone="warn" testid="collimation-offaxis">
        <Big big={t('collimation.off_axis')} sub={t('collimation.off_axis_sub', { px: Math.round(c.star.off_px), limit: Math.round(c.star.limit_px) })} />
        <div className="coll-row"><button type="button" className="primary" data-testid="collimation-slew" disabled={!mount} aria-describedby={mount ? undefined : 'coll-slew-why'} onClick={() => openCard('slew')}>{t('collimation.open_slew')}</button></div>
        {!mount && <p className="hint-text gate-why" id="coll-slew-why" role="note">{t('collimation.slew_why')}</p>}
        <p className="coll-last">{t('collimation.off_axis_hand')}</p>
      </Box>
      <Offset c={c} />
      <div className="coll-row">{end}</div>
    </>)
  } else if (c.flow === 'teach' && c.teach) {
    const k = c.teach
    const steps = <div className="coll-steps" aria-hidden="true">{Array.from({ length: k.of }, (_, i) => <i key={i} className={i + 1 < k.step || k.kind === 'learned' ? 'd' : i + 1 === k.step ? 'r' : ''} />)}</div>
    if (k.kind === 'mark') {
      body = (<>{steps}
        <Box k={t('collimation.k_mark')} testid="collimation-mark"><Big tube={<TubeEnd kind={tube} size={104} />} big={t('collimation.mark_big')} sub={t(`collimation.mark_sub_${tube}`)} /></Box>
        <div className="coll-row">{action(t('collimation.marked'), () => teach('marked'), { primary: true, id: 'collimation-marked' })}{action(t('collimation.cancel'), () => teach('cancel'), { id: 'collimation-cancel' })}</div>
        <p className="coll-last">{t('collimation.mark_last')}</p></>)
    } else if (k.kind === 'turn') {
      body = (<>{steps}<Learned c={c} />
        <Box k={t('collimation.k_turn_one')} testid="collimation-turn">
          <Big tube={<TubeEnd kind={tube} hot={k.screw} turn={1} size={104} />} big={t('collimation.teach_big', { screw: k.screw ?? '', amount: amountWord(k.quarters) })} sub={k.small ? t('collimation.teach_small') : t('collimation.teach_sub')} />
        </Box>
        <Fb tone={k.small ? 'warn' : undefined} testid="collimation-watching">{k.before ? (k.watching ? t('collimation.teach_watching', { before: pct(Math.hypot(k.before[0], k.before[1])), moved: pct(k.moved_pct) }) : t('collimation.teach_before', { before: pct(Math.hypot(k.before[0], k.before[1])) })) : ''}</Fb>
        <div className="coll-row">{action(t('collimation.turned'), () => teach('turned'), { id: 'collimation-turned' })}{action(t('collimation.back'), () => teach('back'), { id: 'collimation-back' })}</div></>)
    } else {
      const pred = c.learning.letters.some((l) => l.predicted)
      body = (<>{steps}<Learned c={c} />
        <Fb>{pred ? t(type === 'newtonian' ? 'collimation.learned_checked' : 'collimation.learned_checked_sct') : t('collimation.learned_all')}</Fb>
        <div className="coll-row">{action(t('collimation.start_live'), () => post('live'), { primary: true, id: 'collimation-live' })}{pred && action(t('collimation.teach_c'), () => teach('teach_c'), { id: 'collimation-teach-c' })}</div>
        <p className="coll-last">{t('collimation.kept_for', { setup: c.setup ?? sub })}</p></>)
    }
  } else if (c.flow === 'check' && c.side_check) {
    const sc = c.side_check
    body = (<>
      <Box k={t('collimation.k_other_side')} testid="collimation-side">
        <Big tube={<TubeEnd kind={tube} size={96} marked={false} />} big={t('collimation.other_side_big')} sub={t('collimation.other_side_sub', { ref: Math.round(c.ref_disc_px ?? c.disc_px ?? 0) })} />
      </Box>
      <Defocus c={c} />
      <Offset c={c} label={t('collimation.side_reading')} />
      <div className="coll-row">{action(t('collimation.side_take'), () => post('side', { step: 'take' }), { primary: true, id: 'collimation-side-take', off: c.warn === 'ring_size' || c.phase === 'off_axis' })}{action(t('collimation.cancel'), () => post('side', { step: 'cancel' }), { id: 'collimation-side-cancel' })}</div>
      <p className="coll-last">{t('collimation.side_first', { x: pct(sc.first[0]), y: pct(sc.first[1]) })}</p>
    </>)
  } else if (c.flow === 'live' && c.side_check?.stage === 'back') {
    const sc = c.side_check
    body = (<>
      <Box k={t('collimation.k_back')} tone="warn" testid="collimation-side-back">
        <Big tube={<TubeEnd kind={tube} size={96} marked={false} />} big={t('collimation.back_big')} sub={t('collimation.back_sub', { avg: pct(sc.avg_pct ?? 0), ref: Math.round(c.ref_disc_px ?? 0) })} />
      </Box>
      <div className="coll-row">{action(t('collimation.back_yes'), () => post('side', { step: 'back' }), { primary: true, id: 'collimation-side-back-yes' })}{end}</div>
    </>)
  } else if (c.flow === 'live' && next) {
    body = (<>
      <Box k={t('collimation.k_next')} testid="collimation-next">
        <Big tube={<TubeEnd kind={tube} hot={next.screw} turn={next.clockwise ? 1 : -1} size={96} />}
          big={t('collimation.next_big', { screw: next.screw, amount: amountWord(next.quarters), direction: next.clockwise ? t('collimation.clockwise') : t('collimation.anticlockwise') })}
          sub={t('collimation.next_sub', { action: next.tighten ? t('collimation.tighten') : t('collimation.loosen'), from: pct(next.from_pct), to: pct(next.expect_pct) })} />
      </Box>
      {lt && <Fb tone={worse ? 'warn' : lt.verdict === 'missed' ? 'warn' : 'ok'} testid="collimation-last">{worse ? t('collimation.last_worse', { screw: lt.screw, before: pct(lt.before_pct), after: pct(lt.after_pct) }) : lt.verdict === 'first_use' ? t('collimation.last_first', { screw: lt.screw, before: pct(lt.before_pct), after: pct(lt.after_pct) }) : lt.verdict === 'missed' ? t('collimation.last_missed', { screw: lt.screw, before: pct(lt.before_pct), after: pct(lt.after_pct), expected: pct(lt.expected_pct) }) : t('collimation.last_ok', { screw: lt.screw, before: pct(lt.before_pct), after: pct(lt.after_pct), expected: pct(lt.expected_pct) })}</Fb>}
      <Offset c={c} />
      <div className="coll-row">{c.two_side && action(t('collimation.check_side'), () => post('side', { step: 'begin' }), { id: 'collimation-side-begin' })}{save}{end}</div>
      <p className="coll-last">{t('collimation.live_foot', { px: Math.round(c.star?.off_px ?? 0), limit: Math.round(c.star?.limit_px ?? 60) })}</p>
    </>)
  } else if (c.flow === 'live' || c.flow === 'done') {
    // live with nothing to turn yet (the shadow is being measured again after a turn), or finished
    const done = c.flow === 'done' || c.collimated
    body = done ? (<>
      <Box k={t('collimation.k_done')} tone="ok" testid="collimation-done">
        <Big big={t('collimation.done_big', { pct: pct(c.offset?.pct ?? c.after?.pct ?? 0) })} sub={t(c.side_check?.avg_pct != null ? 'collimation.done_sub_two' : 'collimation.done_sub', { noise: c.noise_pct.toFixed(1), turns: c.turns, min: Math.max(1, Math.round((Date.now() / 1000 - c.started_unix) / 60)) })} />
        {(c.before || c.after) && <div className="coll-ba">{c.before && <Thumb s={c.before} label="before" />}{c.after && <Thumb s={c.after} label="after" />}</div>}
      </Box>
      {type === 'newtonian' && <Fb tone="warn">{t('collimation.lock_check')}</Fb>}
      <div className="coll-row">{action(t('collimation.again'), () => post('again'), { primary: true, id: 'collimation-again' })}{end}</div>
    </>) : (<>
      <Box k={t('collimation.k_next')} testid="collimation-next"><Big big={t('collimation.settling')} sub={t('collimation.settling_sub')} /></Box>
      <Offset c={c} /><div className="coll-row">{c.two_side && action(t('collimation.check_side'), () => post('side', { step: 'begin' }), { primary: true, id: 'collimation-side-begin' })}{save}{end}</div></>)
  } else if (c.flow === 'measure_only') {
    body = (<>
      <MeasureOnly c={c} type={type} />
      <div className="coll-row">{c.has_screws && action(t('collimation.teach_instead'), () => teach('begin'), { primary: true, id: 'collimation-teach-instead' })}{save}{end}</div>
    </>)
  } else {
    // measure: the defocus hint, the first number, the two ways in
    const kept = c.learning.reused && ready
    body = (<>
      <Defocus c={c} />
      {(c.phase === 'measuring' || !!c.offset) && <Offset c={c} />}
      {c.star && <Fb tone={c.star.on_axis ? 'ok' : 'warn'}>{t('collimation.star_note', { px: Math.round(c.star.off_px), window: c.window_px, secs: 1.5 })}</Fb>}
      {!!c.offset && (kept ? (<>
        <Box k={t('collimation.k_kept')} tone="quiet" testid="collimation-kept"><Big big={t('collimation.kept_q')} sub={t('collimation.kept_sub', { setup: c.setup ?? sub })} /></Box>
        <div className="coll-row">{action(t('collimation.kept_no'), () => post('live'), { primary: true, id: 'collimation-kept-no' })}{action(t('collimation.kept_yes'), () => teach('again'), { id: 'collimation-kept-yes' })}</div>
      </>) : c.has_screws ? (
        <div className="coll-row">
          {action(t('collimation.teach'), () => teach('begin'), { primary: true, id: 'collimation-teach', sub: t('collimation.teach_sub_n', { n: teachTurns, min: teachTurns }) })}
          {action(t('collimation.measure_only'), () => post('measure-only'), { id: 'collimation-measure-only-btn', sub: t('collimation.measure_only_sub2') })}
        </div>
      ) : (<>
        <p className="coll-last">{t('collimation.no_screws', { type: typeWord(type) })}</p>
        <div className="coll-row">{action(t('collimation.measure_only'), () => post('measure-only'), { primary: true, id: 'collimation-measure-only-btn', sub: t('collimation.measure_only_sub2') })}</div>
      </>))}
      <div className="coll-row">{end}</div>
      {!!c.offset && !kept && c.has_screws && <p className="coll-last">{t(`collimation.locks_${tube}`)}</p>}
    </>)
  }

  return (
    <section className="coll" data-testid="collimation-panel" data-phase={c.phase} data-flow={c.flow} data-tour="collimation" aria-label={t('collimation.row')}>
      <div className="coll-head"><b>{t('collimation.row')}</b><span className="sub">{sub}</span><Badge c={c} /></div>
      {c.notice && c.notice.key !== 'collimated' && <Fb tone="warn" testid="collimation-notice">{noticeText(c)}</Fb>}
      {body}
      <ErrorLine error={err} />
    </section>
  )
}

export function noticeText(c: Coll): string {
  const n = c.notice
  if (!n) return ''
  return t(`collimation.notice.${n.key}`, { screw: n.screw ?? '' })
}
