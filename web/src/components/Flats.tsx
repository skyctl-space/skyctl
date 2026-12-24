import { useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, Field, Switch, useAction } from './ui'
import { useSetting } from '../settings'
import { FrameCount, useFrameCount } from './FrameCount'
import { defaultDarkFrames, FLAT_FRAMES, rawFrameBytes, takeSeconds } from '../calframes'
import { useLibrary } from './CalibrationModal'
import { durationText } from '../calline'
import { t, rich } from '../i18n'

/** The range of the target level, in percent. The server moves a request outside it into it (and says so in its answer); the screen does it first and says so. */
const LEVEL_MIN = 10
const LEVEL_MAX = 90

/** Flat-field capture. Lives in the Camera tab: flats belong to the optical train and the camera settings. */
export function Flats({ status }: { status: Status | null }) {
  const [name, setName] = useSetting('capture.flat_name', '')
  const flatFrames = useFrameCount('capture.flat_frames', FLAT_FRAMES)
  const [level, setLevel] = useSetting('capture.flat_level', '50')
  const { err, run } = useAction()
  // a flat dark is taken at the live flat's own exposure: that exposure sets how many frames it takes by default
  const lib = useLibrary(status)
  const flatStem = (name: string) => name.replace(/(_master)?\.(png|fits|ser)$/, '')
  const flatExp = lib?.files.find((f) => f.kind === 'flat' && status?.flats?.name && flatStem(f.file) === flatStem(status.flats.name))?.flat_exposure_us ?? null
  const fdAuto = defaultDarkFrames(flatExp, rawFrameBytes(status?.camera))
  const fdFrames = useFrameCount('capture.flat_dark_frames', fdAuto.count)
  const [step, setStep] = useState<'idle' | 'cap' | 'fdcap'>('idle')
  const [levelNote, setLevelNote] = useState('')
  const busy = !!status && status.capture.state !== 'idle'
  const n = (s: string) => (s.trim() === '' ? undefined : parseFloat(s))
  /** Moves a typed level into the range and says so; returns the level to use (percent). */
  const settleLevel = (): number => {
    const v = n(level)
    if (v === undefined || Number.isNaN(v)) return 50
    const c = Math.min(LEVEL_MAX, Math.max(LEVEL_MIN, v))
    if (c !== v) {
      setLevel(String(c))
      setLevelNote(`${v} % is ${v < LEVEL_MIN ? t('flats.below_the_lowest') : t('flats.above_the_highest')} target level (${LEVEL_MIN} to ${LEVEL_MAX} %): ${v < LEVEL_MIN ? 'raised' : 'lowered'} to ${c} %.`)
    }
    return c
  }
  if (!status?.camera) return <p className="hint-text">{t('flats.open_a_camera_first')}</p>
  return (
    <div>
      <Switch label={t('flats.apply_flat_to_the_live')} checked={!!status.flats?.applied} disabled={!status.flats?.available} onChange={(on) => run(() => api('PUT', '/flats/applied', { enabled: on }))} hint={status.flats?.available ? t('flats.master_flat_name_recordings_stay', { name: status.flats.name }) : t('flats.no_master_flat_yet_capture')} />
      {status.flats?.available && (status.flats.differs?.length ?? 0) > 0 && <div className="warn" role="status">{t('flats.this_flat_was_taken_with', { differs: status.flats.differs.join(', ') })}</div>}
      {status.capture.state === 'flats' ? (
        <div className="confirm" role="status"><p>{status.capture.phase.startsWith(t('flats.flat_dark')) ? t('flats.capturing_flat_darks') : t('flats.capturing_flats')}: {status.capture.phase}</p><div className="hint-text">{t('flats.keep_the_cap_or_diffuser')}</div></div>
      ) : step === 'idle' ? (
        <>
          <FrameCount label={t('flats.flat_frames')} frames={flatFrames} />
          <Field label={t('flats.target_level')} hint={t('flats.at_least_level_min_at', { LEVEL_MIN, LEVEL_MAX })}>{(id) => <input id={id} inputMode="numeric" placeholder={t('flats.level_min_to_level_max', { LEVEL_MIN, LEVEL_MAX })} value={level} onChange={(e) => { setLevel(e.target.value); setLevelNote('') }} onBlur={settleLevel} />}</Field>
          {levelNote && <div className="warn" role="status" data-testid="flat-level-note">{levelNote}</div>}
          <Field label={t('flats.name_optional')}>{(id) => <input id={id} value={name} onChange={(e) => setName(e.target.value)} placeholder={t('flats.e_g_flats_2026_11')} />}</Field>
          <button type="button" className="wide" disabled={busy} onClick={() => { settleLevel(); setStep('cap') }}>{t('flats.start_flats')}</button>
          {status.flats?.available && status.flats.name && (
            <>
              <p className="hint-text" role="status">{status.flats.flat_dark ? t('flats.flat_dark_in_use_flat', { flat_dark: status.flats.flat_dark.split('/').slice(-1)[0].replace(/_master\.png$/, '') }) : t('flats.no_flat_dark_this_flat')}</p>
              <button type="button" className="wide" disabled={busy} onClick={() => setStep('fdcap')}>{t('flats.take_flat_darks_cap_on')}</button>
            </>
          )}
        </>
      ) : step === 'fdcap' ? (
        <div className="confirm" role="alertdialog" aria-label={t('flats.flat_darks')}>
          <p>{t('flats.1_put_the_cap_on')}<br />{t('flats.2_the_exposure_is_set')}<br />{t('flats.3_press_capture')}</p>
          <FrameCount label={t('flats.flat_dark_frames')} frames={fdFrames} byExposure capped={fdAuto.capped && fdFrames.count === fdAuto.count} />
          {flatExp != null && <p className="hint-text">{t('calline.dark_note', { count: fdFrames.count, duration: durationText(takeSeconds(fdFrames.count, flatExp, null)) })}</p>}
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setStep('idle')}>{t('flats.cancel')}</button>
            <button type="button" className="primary grow" disabled={busy} onClick={() => run(async () => { await api('POST', '/capture/flat-darks', { frames: flatExp == null && fdFrames.text === String(fdAuto.count) ? undefined : fdFrames.count }); setStep('idle') })}>{t('flats.capture')}</button>
          </div>
        </div>
      ) : (
        <div className="confirm" role="alertdialog" aria-label={t('flats.flats')}>
          <p>{t('flats.1_put_the_flat_cap')}<br />{rich('flats.2_check_the_picture_is', { mean: Math.round(status.camera.mean * 100), level })}<br />{t('flats.3_press_capture_tracking_is')}</p>
          {levelNote && <div className="warn" role="status">{levelNote}</div>}
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setStep('idle')}>{t('flats.cancel')}</button>
            <button type="button" className="primary grow" disabled={busy} onClick={() => run(async () => {
              const used = settleLevel()
              const r = await api<{ level?: number; level_adjusted?: boolean }>('POST', '/capture/flats', { name: name.trim() || undefined, frames: flatFrames.count, level: used / 100 })
              // the answer carries the level the run really uses: if the server moved it, say so
              if (r.level != null && Math.round(r.level * 100) !== Math.round(used)) { setLevel(String(Math.round(r.level * 100))); setLevelNote(t('flats.the_target_level_was_set', { level: Math.round(r.level * 100) })) }
              setStep('idle')
            })}>{t('flats.capture')}</button>
          </div>
        </div>
      )}
      <ErrorLine error={err} />
    </div>
  )
}
