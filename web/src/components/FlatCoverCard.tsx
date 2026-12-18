import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { useCard } from '../pictureCard'
import { ErrorLine, useAction } from './ui'
import { PictureCard } from './PictureCard'
import { CAP } from './FlatCoverPanel'
import { InlineConfirm } from './InlineConfirm'
import { t } from '../i18n'

/**
 * The flat cover on the stage: open or close the cap and switch the flat light. Its rail button exists only while a cover is connected; the
 * connection is on the Camera tab. Neither the cap nor the light changes while a recording runs, and the card says why.
 */
export function FlatCoverCard({ status }: { status: Status | null }) {
  const [open, , closeIt] = useCard('flatcover')
  const c = status?.flat_cover ?? null
  useEffect(() => { if (open && !c) closeIt() }, [open, c]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!open || !c) return null
  return (
    <PictureCard id="flatcover" home="left" title={t('flatcovercard.flat_cover')} testId="flatcover-card" onClose={closeIt}>
      <FlatCoverBody status={status!} />
    </PictureCard>
  )
}

/** The cap and light of the connected cover: in the card above and in the deep-sky panel. `ask`: moving the cap is confirmed in place first. */
export function FlatCoverBody({ status, ask }: { status: Status; ask?: boolean }) {
  const { err, run } = useAction()
  const [level, setLevel] = useState<string | null>(null)
  const [pending, setPending] = useState<boolean | null>(null)
  const c = status.flat_cover
  if (!c) return null
  const recording = status.capture.state !== 'idle'
  const off = recording ? t('flatcovercard.the_flat_cover_does_not') : null
  const moving = c.cap === 'moving' || c.target_open != null
  const shown = level ?? String(c.brightness ?? '')
  const cap = (open: boolean) => (ask ? setPending(open) : void run(() => api('POST', '/flat-cover/cap', { open })))
  return (
    <>
      <p className="hint-text" aria-live="polite">
        {t('flatcovercard.cap')}{' '}<b>{moving && c.target_open != null ? (c.target_open ? t('flatcovercard.opening') : t('flatcovercard.closing')) : CAP[c.cap] ?? c.cap}</b>
        {c.has_light && <>{' '}{t('flatcovercard.light')}{' '}<b>{c.light_on ? 'on' : 'off'}</b>{c.brightness != null ? <>{' '}{t('flatcovercard.brightness_of_brightness_max', { brightness: c.brightness, brightness_max: c.brightness_max })}</> : null}</>}
      </p>
      <div className="btnrow tight" role="group" aria-label={t('flatcovercard.cap_2')}>
        <button type="button" className={c.cap === 'open' ? 'primary' : undefined} aria-pressed={c.cap === 'open'} disabled={!!off || moving} aria-describedby={off ? 'cover-why' : undefined} onClick={() => cap(true)}>{t('flatcovercard.open_cap')}</button>
        <button type="button" className={c.cap === 'closed' ? 'primary' : undefined} aria-pressed={c.cap === 'closed'} disabled={!!off || moving} aria-describedby={off ? 'cover-why' : undefined} onClick={() => cap(false)}>{t('flatcovercard.close_cap')}</button>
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
      {pending !== null && !off && (
        <InlineConfirm label={t('confirm.cover_label')} action={t(pending ? 'confirm.cover_open_do' : 'confirm.cover_close_do')} onCancel={() => setPending(null)}
          text={t(pending ? 'confirm.cover_open' : 'confirm.cover_close')}
          onConfirm={() => { const open = pending; setPending(null); void run(() => api('POST', '/flat-cover/cap', { open })) }} />
      )}
      {off && <p className="gate-why hint-text" id="cover-why" role="note">{off}</p>}
      <ErrorLine error={err} />
    </>
  )
}
