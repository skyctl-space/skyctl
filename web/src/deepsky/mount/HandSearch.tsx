import { useState } from 'react'
import { api, type Status } from '../../api'
import { InlineConfirm } from '../../components/InlineConfirm'
import { ErrorLine, useAction } from '../../components/ui'
import { fmtNumber, t } from '../../i18n'
import { named } from '../../fleet/scopeName'

/**
 * Search for the target by hand (issue #1333): at a long focal length the field is smaller than a roughly aligned mount's pointing error, so a planet is
 * not in the picture after a Go to. The computer walks the mount in a square spiral around where it points, a picture at each place, and stops at the
 * first picture with a target in it. It moves the mount, so it asks first, it is greyed with its reason whenever it cannot run, and Stop (the mount's own
 * Stop motion, or the one here) ends it at once. The server decides every step as any Go to (the Sun guard, the horizon, the limits); never during a recording.
 */
export function HandSearch({ status, parked, recording }: { status: Status; parked: boolean; recording: boolean }) {
  const act = useAction()
  const [ask, setAsk] = useState(false)
  const hs = status.hand_search
  const running = hs?.state === 'searching'
  const moving = !!status.goto || !!status.mount?.slewing
  const why = !status.camera ? t('deepsky.mount.hs_why_camera')
    : status.optics.scale_arcsec_per_px == null ? t('deepsky.mount.hs_why_scale')
    : parked ? t('deepsky.mount.parked_why')
    : recording ? t('deepsky.mount.recording_why')
    : moving && !running ? t('deepsky.mount.moving_why')
    : null
  const start = () => { setAsk(false); void act.run(() => api('POST', '/mount/hand-search/start', {})) }
  const line = !hs ? null
    : hs.state === 'searching' ? t('deepsky.mount.hs_searching', { look: hs.look, looks: hs.looks })
    : hs.state === 'found' ? t('deepsky.mount.hs_found', { look: hs.look })
    : hs.state === 'not_found' ? t('deepsky.mount.hs_not_found', { looks: hs.looks })
    : hs.state === 'stopped' ? t('deepsky.mount.hs_stopped')
    : t('deepsky.mount.hs_failed')
  return (
    <div data-testid="ds-hand-search">
      {running
        ? <button type="button" className="stop rescue" data-testid="ds-hand-search-stop" onClick={() => { void act.run(() => api('POST', '/mount/hand-search/stop')) }}>{t('deepsky.mount.hs_stop')}</button>
        : <button type="button" data-testid="ds-hand-search-start" disabled={act.busy || !!why} aria-describedby={why ? 'ds-hs-why' : undefined} onClick={() => setAsk(true)}>{t('deepsky.mount.hs_start')}</button>}
      {ask && <InlineConfirm label={t('deepsky.mount.hs_start')} text={t('deepsky.mount.hs_ask')} action={named(t('deepsky.mount.hs_start'))} onCancel={() => setAsk(false)} onConfirm={start} />}
      {why && !running && <p id="ds-hs-why" className="hint-text" data-why="">{why}</p>}
      {line && <p className="hint-text" role="status" data-testid="ds-hand-search-line">{line}{hs?.state === 'found' ? ` ${t('deepsky.mount.hs_found_from', { east: fmtNumber(hs.east_arcmin, { maximumFractionDigits: 1 }), north: fmtNumber(hs.north_arcmin, { maximumFractionDigits: 1 }) })}` : ''}</p>}
      <ErrorLine error={act.err} />
    </div>
  )
}
