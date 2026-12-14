import { useEffect } from 'react'
import { api, Status } from '../api'
import { useCard } from '../pictureCard'
import { ErrorLine, useAction } from './ui'
import { PictureCard } from './PictureCard'
import { t, rich } from '../i18n'

/**
 * The filter wheel on the stage: one button per slot, named as the owner named them. Its rail button exists only while a wheel is connected; the
 * connection, the names and the slot count are on the Camera tab. The wheel does not turn while a recording runs (a frame taken during the turn is
 * spoiled), and says why.
 */
export function FilterWheelCard({ status }: { status: Status | null }) {
  const [open, , closeIt] = useCard('filterwheel')
  const { err, run } = useAction()
  const w = status?.filter_wheel ?? null
  // a wheel that is gone takes its card with it
  useEffect(() => { if (open && !w) closeIt() }, [open, w]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!open || !w) return null
  const recording = !!status && status.capture.state !== 'idle'
  const off = recording ? t('filterwheelcard.the_filter_wheel_does_not') : null
  return (
    <PictureCard id="filterwheel" home="left" title={t('filterwheelcard.filter_wheel')} testId="filterwheel-card" onClose={closeIt}>
      <p className="hint-text" aria-live="polite" title={w.identity ? t('filterwheelcard.serial_identity', { identity: w.identity }) : undefined}>
        {w.moving ? <>{t('filterwheelcard.turning')}{w.target != null ? <> {' '}{rich('filterwheelcard.to_filters', { filters: w.filters[w.target] })}</> : ''}…</> : <>{rich('filterwheelcard.in_the_light_path_filter', { filter: w.filter ?? '?', position: (w.position ?? 0) + 1, slots: w.slots })}</>}
      </p>
      <div className="btnrow tight wrap" role="group" aria-label={t('filterwheelcard.filters')}>
        {w.filters.map((f, i) => (
          <button key={i} type="button" className={w.position === i ? 'primary' : undefined} aria-pressed={w.position === i} disabled={!!off || w.moving} aria-describedby={off ? 'efw-why' : undefined} onClick={() => run(() => api('POST', '/filter-wheel/select', { slot: i }))}>{f}</button>
        ))}
      </div>
      {off && <p className="gate-why hint-text" id="efw-why" role="note">{off}</p>}
      {w.stuck && (
        <div role="alert">
          <p className="hint-text">{t('filterwheelcard.the_wheel_has_not_said')}</p>
          <div className="btnrow tight">
            <button type="button" className="primary grow" onClick={() => run(async () => { await api('POST', '/filter-wheel/close'); await api('POST', '/filter-wheel/open', { driver: w.driver, id: w.id }) })}>{t('filterwheelcard.reconnect_filter_wheel')}</button>
          </div>
        </div>
      )}
      <ErrorLine error={err} />
    </PictureCard>
  )
}
