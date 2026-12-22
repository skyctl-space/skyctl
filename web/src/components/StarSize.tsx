import { useEffect, useRef, useState } from 'react'
import { api, type StarSize as Size, type Status } from '../api'
import { isStarry, profileOf } from '../profile'
import { ErrorLine, Switch, useAction } from './ui'
import { Term } from './Term'
import { t, tr } from '../i18n'

/** Profiles whose picture has stars: the number means nothing on the Sun, the Moon or a planet's disc (ADR 0021: greyed with the reason, never hidden). */
export const hasStars = (status: Status | null) => isStarry(profileOf(status))

/** Why the star size cannot be measured now, or null. */
export function starSizeOff(status: Status | null): string | null {
  if (!status?.camera) return t('starsize.why_camera')
  if (!hasStars(status)) return t('starsize.why_profile')
  return null
}

/**
 * The size of the stars in the picture on the screen, as a number to focus by: the half-flux radius (smaller is sharper) and the FWHM, a median over the
 * stars that can be trusted, with their count. With no usable star it says so and shows no number. Measured on request, or every few seconds while
 * "Keep measuring" is on (a still's picture changes only when you expose again).
 */
export function StarSize({ status, singleFrames = false }: { status: Status | null; /** the deep-sky screen: there is no Video or Still to name */ singleFrames?: boolean }) {
  const { err, run } = useAction()
  const [size, setSize] = useState<Size | null>(null)
  const [keep, setKeep] = useState(false)
  const [busy, setBusy] = useState(false)
  const off = starSizeOff(status)
  const measure = () => run(async () => { setBusy(true); try { setSize(await api<Size>('GET', '/focus/star-size')) } finally { setBusy(false) } })
  const again = useRef(measure)
  again.current = measure
  useEffect(() => {
    if (!keep || off) return
    let live = true
    let timer: ReturnType<typeof setTimeout>
    const tick = async () => { await again.current(); if (live) timer = setTimeout(tick, 4000) }
    void tick()
    return () => { live = false; clearTimeout(timer) }
  }, [keep, off])
  useEffect(() => { if (off) setKeep(false) }, [off])
  return (
    <div className="star-size" data-testid="star-size">
      <div className="btnrow tight">
        <button type="button" className="grow" data-testid="star-size-measure" disabled={!!off || busy} aria-describedby={off ? 'star-size-why' : undefined} onClick={() => void measure()}>{t('starsize.measure')}</button>
      </div>
      <Switch label={t('starsize.keep')} checked={keep} disabled={!!off} describedBy="star-size-why" hint={t(singleFrames ? 'starsize.keep_hint_frames' : 'starsize.keep_hint')} onChange={setKeep} />
      {off && <p className="gate-why hint-text" id="star-size-why" role="note">{off}</p>}
      {!off && size && (size.measured ? (
        <div role="status" aria-live="polite" data-testid="star-size-result">
          <dl className="star-size-values">
            <div><dt>{t('starsize.hfr')}</dt><dd>{t('starsize.px', { value: size.hfr_px.toFixed(2) })}{size.hfr_arcsec != null && <small> {t('starsize.arcsec', { value: size.hfr_arcsec.toFixed(2) })}</small>}</dd></div>
            <div><dt>{t('starsize.fwhm')}</dt><dd>{t('starsize.px', { value: size.fwhm_px.toFixed(2) })}{size.fwhm_arcsec != null && <small> {t('starsize.arcsec', { value: size.fwhm_arcsec.toFixed(2) })}</small>}</dd></div>
          </dl>
          <p className="hint-text">{t('starsize.median_of', { count: size.stars })}{size.clipped > 0 ? ' ' + t('starsize.some_clipped', { count: size.clipped }) : ''}</p>
        </div>
      ) : (
        <p className="solve-fail" role="alert" data-testid="star-size-none">{tr(size.message_key, undefined, size.message)}</p>
      ))}
      <p className="hint-text"><Term id="hfr" /></p>
      <ErrorLine error={err} />
    </div>
  )
}
