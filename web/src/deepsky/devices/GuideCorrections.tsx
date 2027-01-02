// How the guider corrects (docs/project/deep-sky/guiding-assistant, page 06): a property of this guide camera on this mount, saved like its
// calibration. Every change is one PUT and a running guider takes it at its next frame. The Measured line is the Guiding Assistant's last result.
import { useEffect, useState } from 'react'
import { api, type AssistDoc, type AssistResult, type DecModeWord, type GuideAlgoWord, type GuideAxisDoc, type GuideSettingsDoc, type Status } from '../../api'
import { ErrorLine, Switch, ToneIcon, useAction } from '../../components/ui'
import { fmtNumber, parseNumber, t } from '../../i18n'
import { formatTime } from '../../timeofday'

/** A minimum move on Auto is a number that follows the scale: two decimals are shown (and a typed value is compared with them). */
const px2 = (v: number) => Math.round(v * 100) / 100

const MODES: DecModeWord[] = ['both', 'north_only', 'south_only', 'off']

/** A number that is sent when the person leaves the field or presses Enter; a value the box refuses goes back to what it holds. */
function Num({ label, value, min, max, step, disabled, describedBy, testid, save, tag }: { label: string; value: number; min: number; max: number; step: number; disabled?: boolean; describedBy?: string; testid: string; save: (v: number) => void; tag?: string }) {
  // a text field, not type=number: a number field shows the browser's own decimal mark (a comma on a French machine) whatever the page's language
  const [text, setText] = useState(fmtNumber(value))
  useEffect(() => setText(fmtNumber(value)), [value])
  const send = () => {
    const v = parseNumber(text)
    if (!Number.isFinite(v)) return setText(fmtNumber(value))
    if (v !== value) save(v)
  }
  return (
    <label>{label}
      <span className={tag ? 'eq-auto-box' : undefined}>
        {tag && <span className="eq-auto-tag" data-testid={`${testid}-auto`}>{tag}</span>}
        <input type="text" inputMode="decimal" autoComplete="off" data-min={min} data-max={max} data-step={step} value={text} disabled={disabled} aria-describedby={describedBy} data-testid={testid}
          onChange={(e) => setText(e.target.value)} onBlur={send} onKeyDown={(e) => { if (e.key === 'Enter') send() }} />
      </span>
    </label>
  )
}

/** What the minimum moves follow, one sentence for the state they are in, with a way back to Auto for an axis that is the person's own. */
function MinMoveWhy({ doc, save, locked }: { doc: GuideSettingsDoc; save: (p: Record<string, unknown>) => void; locked: boolean }) {
  const { ra, dec } = doc.min_move_auto
  const scale = doc.scale_arcsec_px
  const smart = px2(doc.min_move_smart_px)
  const sc = scale != null ? scale.toFixed(2) : ''
  const key = ra && dec ? (scale != null ? 'auto' : 'auto_no_scale') : ra ? 'ra_auto' : dec ? 'dec_auto' : 'both_own'
  return (
    <p className="hint-text" id="eq-min-why" data-testid="eq-min-why">
      {t(`deepsky.corr.min_move_why_${key}`, { scale: sc, ra: px2(doc.min_move_px.ra), dec: px2(doc.min_move_px.dec) })}{' '}
      {!ra && <button type="button" className="linklike" disabled={locked} data-testid="eq-min-ra-back" onClick={() => save({ min_move_auto: { ra: true } })}>{t('deepsky.corr.back_to_auto_ra', { px: smart })}</button>}{' '}
      {!dec && <button type="button" className="linklike" disabled={locked} data-testid="eq-min-dec-back" onClick={() => save({ min_move_auto: { dec: true } })}>{t('deepsky.corr.back_to_auto_dec', { px: smart })}</button>}{' '}
      <Phd2 name={t('deepsky.corr.phd2_min_move')} />
    </p>
  )
}

export function useGuideCorrections(status: Status) {
  const [doc, setDoc] = useState<GuideSettingsDoc | null>(null)
  const [last, setLast] = useState<AssistResult | null>(null)
  const act = useAction()
  const assisting = !!status.guide?.assistant
  const dec = status.guide?.dec
  // read again when anything it shows may have changed: the camera, the mount, the chosen values (another screen) and the end of a measurement
  const key = [status.guide_camera?.id, status.guide_camera?.binning, status.guide_camera?.focal_mm, status.guide_camera?.pixel_um, !!status.mount, dec?.mode, dec?.backlash_set_ms, dec?.backlash_adjust, assisting].join('|')
  useEffect(() => {
    let live = true
    void api<GuideSettingsDoc>('GET', '/guide/settings').then((r) => { if (live) setDoc(r) }).catch(() => { /* the block stays away */ })
    if (!assisting) void api<AssistDoc>('GET', '/guide/assistant').then((r) => { if (live) setLast(r.results[0] ?? null) }).catch(() => { /* no Measured line */ })
    return () => { live = false }
  }, [key]) // eslint-disable-line react-hooks/exhaustive-deps
  const save = (patch: Record<string, unknown>) => void act.run(async () => {
    try { setDoc(await api<GuideSettingsDoc>('PUT', '/guide/settings', patch)) } catch (e) { setDoc((d) => (d ? { ...d } : d)); throw e }
  })
  return { doc, last, save, busy: act.busy, err: act.err }
}
export type Corrections = ReturnType<typeof useGuideCorrections>

export function GuideCorrections({ status, c }: { status: Status; c: Corrections }) {
  const { doc, last, save } = c
  if (!doc) return null
  const oneWay = doc.dec_mode !== 'both'
  const locked = !doc.can_save
  const when = last ? formatTime(new Date(last.at_unix * 1000)) : ''
  return (
    <div className="eq-corr" data-testid="eq-corrections">
      <h4>{t('deepsky.corr.title')} <span className="hint-text">{status.mount ? t('deepsky.corr.for_mount') : t('deepsky.corr.need_mount')}</span></h4>
      <div role="group" aria-label={t('deepsky.corr.dec_guiding')}>
        <span className="eq-corr-label">{t('deepsky.corr.dec_guiding')}</span>
        <div className="seg">{MODES.map((m) => <button key={m} type="button" className={doc.dec_mode === m ? 'on' : ''} aria-pressed={doc.dec_mode === m} disabled={locked || c.busy} data-testid={`eq-dec-${m}`} onClick={() => save({ dec_mode: m })}>{t(`deepsky.corr.mode_${m}`)}</button>)}</div>
      </div>
      <p className="hint-text">{t(`deepsky.corr.why_${doc.dec_mode}`)}</p>
      <div className="eq-corr-lash">
        <Num label={t('deepsky.corr.backlash_ms')} value={Math.round(doc.backlash_ms)} min={0} max={3000} step={10} disabled={locked || oneWay} describedBy="eq-lash-why" testid="eq-backlash" save={(v) => save({ backlash_ms: v })} />
        <Switch checked={doc.backlash_adjust} onChange={(v) => save({ backlash_adjust: v })} label={t('deepsky.corr.adjust')} disabled={locked || oneWay} describedBy="eq-lash-why" />
      </div>
      <p className="hint-text" id="eq-lash-why" data-why={oneWay ? '' : undefined}>{oneWay ? t('deepsky.corr.lash_one_way') : doc.backlash_ms > 0 ? t('deepsky.corr.lash_on') : t('deepsky.corr.lash_off')}</p>
      <div className="eq-corr-two">
        <Num label={t('deepsky.corr.min_move_ra_px')} value={px2(doc.min_move_px.ra)} min={0} max={20} step={0.05} disabled={locked} describedBy="eq-min-why" testid="eq-min-ra" tag={doc.min_move_auto.ra ? t('deepsky.corr.auto_tag') : undefined} save={(v) => save({ min_move_px: { ra: v } })} />
        <Num label={t('deepsky.corr.min_move_dec_px')} value={px2(doc.min_move_px.dec)} min={0} max={20} step={0.05} disabled={locked} describedBy="eq-min-why" testid="eq-min-dec" tag={doc.min_move_auto.dec ? t('deepsky.corr.auto_tag') : undefined} save={(v) => save({ min_move_px: { dec: v } })} />
      </div>
      <MinMoveWhy doc={doc} save={save} locked={locked || c.busy} />
      {status.guide?.dec?.drifting_against && <p className="ga-moves" role="status"><ToneIcon tone="warn" size={12} /> {t('deepsky.corr.drifting')}</p>}
      {last && (
        <p className="eq-measured" data-testid="eq-measured">
          <span className="badge ok"><ToneIcon tone="ok" size={10} /> {t('deepsky.corr.measured')}</span>{' '}
          <span className="hint-text">{last.backlash ? t('deepsky.corr.measured_line_backlash', { time: when, seeing: last.seeing_arcsec.toFixed(2), s: (last.backlash.ms / 1000).toFixed(1) }) : t('deepsky.corr.measured_line', { time: when, seeing: last.seeing_arcsec.toFixed(2) })}</span>
        </p>
      )}
      <ErrorLine error={c.err} />
    </div>
  )
}

// PHD2's names are kept as they are, in every language: they are what a PHD2 user looks for.
const ALGOS: Record<GuideAlgoWord, { phd2: string; forRa: boolean }> = {
  hysteresis: { phd2: 'Hysteresis', forRa: true },
  resist_switch: { phd2: 'Resist Switch', forRa: false },
  low_pass_2: { phd2: 'LowPass2', forRa: true },
  low_pass: { phd2: 'LowPass', forRa: true },
  z_filter: { phd2: 'Z-Filter', forRa: true },
}
const ORDER: GuideAlgoWord[] = ['hysteresis', 'resist_switch', 'low_pass_2', 'low_pass', 'z_filter']

function Phd2({ name }: { name: string }) { return <span className="eq-phd2">{t('deepsky.corr.phd2_name', { name })}</span> }

/** The choice of a correction method: our name with PHD2's small beside it, and a list of rows that each say what the method does. */
function Method({ axis, value, disabled, save }: { axis: 'ra' | 'dec'; value: GuideAlgoWord; disabled: boolean; save: (a: GuideAlgoWord) => void }) {
  const [open, setOpen] = useState(false)
  const list = ORDER.filter((a) => axis === 'dec' || ALGOS[a].forRa)
  return (
    <div className="eq-method">
      <button type="button" className="eq-method-pick" aria-haspopup="listbox" aria-expanded={open} disabled={disabled} data-testid={`eq-${axis}-method`} onClick={() => setOpen(!open)}>
        <b>{t(`deepsky.corr.algo_${value}`)}</b><Phd2 name={ALGOS[value].phd2} /><span aria-hidden="true">▾</span>
      </button>
      {open && (
        <ul className="eq-method-list" role="listbox" aria-label={t('deepsky.corr.method')}>
          {list.map((a) => (
            <li key={a} role="option" aria-selected={a === value}>
              <button type="button" className={a === value ? 'on' : ''} data-testid={`eq-${axis}-${a}`} onClick={() => { setOpen(false); if (a !== value) save(a) }}>
                <span className="eq-method-head"><b>{t(`deepsky.corr.algo_${a}`)}</b><Phd2 name={ALGOS[a].phd2} /></span>
                <span className="hint-text">{t(`deepsky.corr.algo_${a}_why`)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

/** One axis: the method, then only that method's values, PHD2's range and default said once under them. */
function AxisBox({ axis, a, disabled, offWhy, save }: { axis: 'ra' | 'dec'; a: GuideAxisDoc; disabled: boolean; offWhy: boolean; save: (p: Record<string, unknown>) => void }) {
  const set = (p: Record<string, unknown>) => save({ [axis]: p })
  const pct = (v: number) => Math.round(v * 100)
  const id = `eq-${axis}-why`
  const off = disabled || offWhy
  return (
    <div className="eq-axis" role="group" aria-label={t(`deepsky.corr.axis_${axis}`)} data-testid={`eq-axis-${axis}`} data-off={offWhy ? '' : undefined}>
      <h5>{t(`deepsky.corr.axis_${axis}`)} <span className="hint-text">{t('deepsky.corr.how')}</span></h5>
      <Method axis={axis} value={a.algorithm} disabled={off} save={(v) => set({ algorithm: v })} />
      <div className="eq-corr-two">
        {a.algorithm === 'hysteresis' && <>
          <Num label={t('deepsky.corr.aggression')} value={pct(a.aggression)} min={0} max={200} step={5} disabled={off} describedBy={id} testid={`eq-${axis}-aggression`} save={(v) => set({ aggression: v / 100 })} />
          <Num label={t('deepsky.corr.hysteresis')} value={pct(a.hysteresis)} min={0} max={99} step={5} disabled={off} describedBy={id} testid={`eq-${axis}-hysteresis`} save={(v) => set({ hysteresis: v / 100 })} />
        </>}
        {a.algorithm === 'resist_switch' && <>
          <Num label={t('deepsky.corr.aggression')} value={pct(a.aggression)} min={1} max={100} step={5} disabled={off} describedBy={id} testid={`eq-${axis}-aggression`} save={(v) => set({ aggression: v / 100 })} />
          <Switch checked={a.fast_switch} onChange={(v) => set({ fast_switch: v })} label={t('deepsky.corr.fast_switch')} disabled={off} describedBy={id} />
        </>}
        {a.algorithm === 'low_pass_2' && <Num label={t('deepsky.corr.aggression')} value={Math.round(a.aggressiveness)} min={0} max={100} step={5} disabled={off} describedBy={id} testid={`eq-${axis}-aggressiveness`} save={(v) => set({ aggressiveness: v })} />}
        {a.algorithm === 'low_pass' && <Num label={t('deepsky.corr.slope_weight')} value={a.slope_weight} min={0} max={20} step={0.5} disabled={off} describedBy={id} testid={`eq-${axis}-slope`} save={(v) => set({ slope_weight: v })} />}
        {a.algorithm === 'z_filter' && <Num label={t('deepsky.corr.exp_factor')} value={a.exp_factor} min={1} max={20} step={0.5} disabled={off} describedBy={id} testid={`eq-${axis}-exp`} save={(v) => set({ exp_factor: v })} />}
      </div>
      <p className="hint-text" id={id} data-why={offWhy ? '' : undefined}>{offWhy ? t('deepsky.corr.axis_off') : t(`deepsky.corr.params_${a.algorithm}`)}</p>
      {!offWhy && <p className="hint-text"><Phd2 name={t(`deepsky.corr.phd2_params_${a.algorithm}`)} /></p>}
    </div>
  )
}

/** The rarer corrections, inside the Inspector's Advanced fold: one box per axis, the longest pulses and the largest move. */
export function GuideAdvancedCorrections({ c }: { c: Corrections }) {
  const { doc, save } = c
  if (!doc) return null
  const locked = !doc.can_save
  const cut = doc.link_cap_ms < Math.max(doc.max_ra_ms, doc.max_dec_ms)
  return (
    <div className="eq-corr">
      <AxisBox axis="ra" a={doc.ra} disabled={locked} offWhy={false} save={save} />
      <AxisBox axis="dec" a={doc.dec} disabled={locked} offWhy={doc.dec_mode === 'off'} save={save} />
      <div className="eq-corr-two">
        <Num label={t('deepsky.corr.max_ra_ms')} value={doc.max_ra_ms} min={50} max={8000} step={50} disabled={locked} describedBy="eq-pulse-why" testid="eq-max-ra" save={(v) => save({ max_ra_ms: v })} />
        <Num label={t('deepsky.corr.max_dec_ms')} value={doc.max_dec_ms} min={50} max={8000} step={50} disabled={locked} describedBy="eq-pulse-why" testid="eq-max-dec" save={(v) => save({ max_dec_ms: v })} />
      </div>
      <p className="hint-text" id="eq-pulse-why">{cut ? t('deepsky.corr.pulse_why_cut', { cap: doc.link_cap_ms }) : t('deepsky.corr.pulse_why')}</p>
      <Num label={t('deepsky.corr.max_move')} value={doc.max_move_px} min={0.5} max={20} step={0.5} disabled={locked} describedBy="eq-move-why" testid="eq-max-move" save={(v) => save({ max_move_px: v })} />
      <p className="hint-text" id="eq-move-why">{t('deepsky.corr.max_move_why')}</p>
    </div>
  )
}
