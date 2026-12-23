// How the guider corrects (docs/project/deep-sky/guiding-assistant, page 06): a property of this guide camera on this mount, saved like its
// calibration. Every change is one PUT and a running guider takes it at its next frame. The Measured line is the Guiding Assistant's last result.
import { useEffect, useState } from 'react'
import { api, type AssistDoc, type AssistResult, type DecModeWord, type GuideSettingsDoc, type Status } from '../../api'
import { ErrorLine, Switch, ToneIcon, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { formatTime } from '../../timeofday'

const MODES: DecModeWord[] = ['both', 'north_only', 'south_only', 'off']

/** A number that is sent when the person leaves the field or presses Enter; a value the box refuses goes back to what it holds. */
function Num({ label, value, min, max, step, disabled, describedBy, testid, save }: { label: string; value: number; min: number; max: number; step: number; disabled?: boolean; describedBy?: string; testid: string; save: (v: number) => void }) {
  const [text, setText] = useState(String(value))
  useEffect(() => setText(String(value)), [value])
  const send = () => {
    const v = Number(text)
    if (text.trim() === '' || !Number.isFinite(v)) return setText(String(value))
    if (v !== value) save(v)
  }
  return (
    <label>{label}
      <input type="number" inputMode="decimal" min={min} max={max} step={step} value={text} disabled={disabled} aria-describedby={describedBy} data-testid={testid}
        onChange={(e) => setText(e.target.value)} onBlur={send} onKeyDown={(e) => { if (e.key === 'Enter') send() }} />
    </label>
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
      <div className="eq-corr-three">
        <Num label={t('deepsky.corr.min_move_ra_px')} value={doc.min_move_px.ra} min={0} max={5} step={0.05} disabled={locked} testid="eq-min-ra" save={(v) => save({ min_move_px: { ra: v } })} />
        <Num label={t('deepsky.corr.min_move_dec_px')} value={doc.min_move_px.dec} min={0} max={5} step={0.05} disabled={locked} testid="eq-min-dec" save={(v) => save({ min_move_px: { dec: v } })} />
        <Num label={t('deepsky.corr.aggression')} value={Math.round(doc.aggression * 100)} min={10} max={100} step={5} disabled={locked} testid="eq-aggression" save={(v) => save({ aggression: v / 100 })} />
      </div>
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

/** The rarer corrections, inside the Inspector's Advanced fold. */
export function GuideAdvancedCorrections({ c }: { c: Corrections }) {
  const { doc, save } = c
  if (!doc) return null
  return (
    <div className="eq-corr">
      <div className="eq-corr-three">
        <Num label={t('deepsky.corr.hysteresis')} value={Math.round(doc.advanced.ra_hysteresis * 100)} min={0} max={90} step={5} disabled={!doc.can_save} testid="eq-hysteresis" save={(v) => save({ advanced: { ra_hysteresis: v / 100 } })} />
        <Num label={t('deepsky.corr.max_move')} value={doc.advanced.max_move_px} min={0.5} max={20} step={0.5} disabled={!doc.can_save} testid="eq-max-move" save={(v) => save({ advanced: { max_move_px: v } })} />
      </div>
      <Switch checked={doc.advanced.dec_resist_switch} onChange={(v) => save({ advanced: { dec_resist_switch: v } })} label={t('deepsky.corr.resist_switch')} disabled={!doc.can_save} />
    </div>
  )
}
