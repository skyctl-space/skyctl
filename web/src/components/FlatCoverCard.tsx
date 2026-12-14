import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { useCard } from '../pictureCard'
import { ErrorLine, useAction } from './ui'
import { PictureCard } from './PictureCard'
import { CAP } from './FlatCoverPanel'
import { t } from '../i18n'

/**
 * The flat cover on the stage: open or close the cap and switch the flat light. Its rail button exists only while a cover is connected; the
 * connection is on the Camera tab. Neither the cap nor the light changes while a recording runs, and the card says why.
 */
export function FlatCoverCard({ status }: { status: Status | null }) {
  const [open, , closeIt] = useCard('flatcover')
  const { err, run } = useAction()
  const [level, setLevel] = useState<string | null>(null)
  const c = status?.flat_cover ?? null
  useEffect(() => { if (open && !c) closeIt() }, [open, c]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!open || !c) return null
  const recording = !!status && status.capture.state !== 'idle'
  const off = recording ? t('flatcovercard.the_flat_cover_does_not') : null
  const moving = c.cap === 'moving' || c.target_open != null
  const shown = level ?? String(c.brightness ?? '')
  return (
    <PictureCard id="flatcover" home="left" title={t('flatcovercard.flat_cover')} testId="flatcover-card" onClose={closeIt}>
      <p className="hint-text" aria-live="polite">
        {t('flatcovercard.cap')}{' '}<b>{moving && c.target_open != null ? (c.target_open ? t('flatcovercard.opening') : t('flatcovercard.closing')) : CAP[c.cap] ?? c.cap}</b>
        {c.has_light && <> {' '}{t('flatcovercard.light')}{' '}<b>{c.light_on ? 'on' : 'off'}</b>{c.brightness != null ? <> {' '}{t('flatcovercard.brightness_of_brightness_max', { brightness: c.brightness, brightness_max: c.brightness_max })}</> : null}</>}
      </p>
      <div className="btnrow tight" role="group" aria-label={t('flatcovercard.cap_2')}>
        <button type="button" className={c.cap === 'open' ? 'primary' : undefined} aria-pressed={c.cap === 'open'} disabled={!!off || moving} aria-describedby={off ? 'cover-why' : undefined} onClick={() => run(() => api('POST', '/flat-cover/cap', { open: true }))}>{t('flatcovercard.open_cap')}</button>
        <button type="button" className={c.cap === 'closed' ? 'primary' : undefined} aria-pressed={c.cap === 'closed'} disabled={!!off || moving} aria-describedby={off ? 'cover-why' : undefined} onClick={() => run(() => api('POST', '/flat-cover/cap', { open: false }))}>{t('flatcovercard.close_cap')}</button>
      </div>
      {c.has_light && (
        <>
          <div className="btnrow tight" role="group" aria-label={t('flatcovercard.flat_light')}>
            <button type="button" className={c.light_on ? 'primary' : undefined} aria-pressed={c.light_on} disabled={!!off} aria-describedby={off ? 'cover-why' : undefined} onClick={() => run(() => api('POST', '/flat-cover/light', { on: !c.light_on }))}>{c.light_on ? t('flatcovercard.light_off') : t('flatcovercard.light_on')}</button>
          </div>
          <div className="field">
            <label htmlFor="cover-level">{t('flatcovercard.brightness_0_to_brightness_max', { brightness_max: c.brightness_max })}</label>
            <input id="cover-level" className="num" inputMode="numeric" disabled={!!off} value={shown}
              onChange={(e) => setLevel(e.target.value)}
              onBlur={() => { const v = parseInt(level ?? '', 10); if (!Number.isNaN(v)) run(() => api('POST', '/flat-cover/light', { brightness: Math.min(c.brightness_max, Math.max(0, v)) })); setLevel(null) }}
              onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur() }} />
          </div>
        </>
      )}
      {off && <p className="gate-why hint-text" id="cover-why" role="note">{off}</p>}
      <ErrorLine error={err} />
    </PictureCard>
  )
}
