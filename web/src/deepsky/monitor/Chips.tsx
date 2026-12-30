import { useStorage, framesLeft } from '../../components/Storage'
import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { serverTime } from '../../timeofday'
import { useRunFrames } from '../history'
import { MiniGrid } from '../mosaic/PanelGrid'
import { mosaicOf, runPlace } from '../mosaic/model'
import { usePanelShares } from '../mosaic/PanelsCard'
import { usePlans } from '../plan/api'
import { activeRun } from '../plan/run'
import { TargetDisc } from '../TargetDisc'
import { filterTone, runningNow, useBoxNow, useNightPlan } from './data'
import { useFollow } from './follow'
import { grewOf, useSilenced } from '../limits/grew'
import '../target.css'

/** A filter as its letter on its colour. */
export const FilterMark = ({ name }: { name: string }) => <span className="fil" data-filter={filterTone(name) ?? undefined}>{name}</span>

/**
 * The top chips of the picture while a run goes (visual/07-monitor): the target with its disc, the filter with a ring for the exposure under way and the
 * frames done, then the stars' size and count of the last finished frame. Only what the box has measured: no chip for a number it does not have.
 */
export function TopChips({ c }: { c: PanelCtx }) {
  const status = c.status
  const { data } = useRunFrames(c)
  const follow = useFollow(status)
  useSilenced()
  const grew = grewOf(status)
  const plans = usePlans()
  const live = activeRun(status)
  const place = live ? runPlace(live, plans.doc) : null
  const { share } = usePanelShares(c, place?.target ?? null)
  const mz = mosaicOf(place?.target)
  if (!runningNow(status)) return null
  const run = activeRun(status)
  const fp = status?.filter_plan?.phase === 'running' ? status.filter_plan : null
  const frames = data?.frames ?? []
  const last = frames[frames.length - 1]
  const done = fp ? fp.frames_done : status!.capture.done
  const total = fp ? fp.frames_total : status!.capture.total
  const filter = fp?.filter ?? status?.filter_wheel?.filter ?? null
  const secs = follow?.each ?? last?.exposure_s ?? null
  const ring = follow ? Math.min(1, follow.into / follow.each) : 0
  const count = total ? t('deepsky.mon.frames_of', { done, total }) : t('deepsky.mon.frames', { done })
  return (
    <div className="lv-chips lv-run" data-testid="ds-run-chips">
      {place && run?.target_name && <span className="lv-chip lv-chip-target" data-chip="target"><TargetDisc n={place.number} /> <b>{place.name}</b></span>}
      {place?.panel && <span className="lv-chip" data-chip="panel" data-testid="ds-panel-chip">{mz && <MiniGrid m={mz} now={place.panel.id} done={(id) => share(id) >= 1} />} {t('mosaic.panel_of', { n: place.panel.label, of: place.panel.of })}</span>}
      <span className="lv-chip" data-chip="filter" data-testid="ds-follow" role="progressbar" aria-label={t('deepsky.follow_label')} aria-valuemin={0} aria-valuemax={follow ? Math.round(follow.each * 10) / 10 : 1} aria-valuenow={follow ? Math.round(follow.into * 10) / 10 : 0}>
        <svg className="lv-ring" viewBox="0 0 20 20" width="16" height="16" aria-hidden="true"><circle cx="10" cy="10" r="7" /><circle className="on" cx="10" cy="10" r="7" pathLength="100" strokeDasharray={`${Math.round(ring * 100)} 100`} /></svg>
        {filter && <FilterMark name={filter} />}
        {filter && status?.flats?.applied && <span className="lv-flat" data-testid="ds-chip-flat" title={t('deepsky.chip_flat_title', { filter })}>{t('deepsky.chip_flat')}</span>}
        <span>{secs != null ? t('deepsky.mon.frames_exposure', { frames: count, seconds: String(Math.round(secs * 100) / 100) }) : count}</span>
      </span>
      <span className="lv-spring" />
      {grew && !grew.silenced ? <span className="lv-chip warn" data-chip="hfr">{t('limits.chip_grew', { hfr: grew.hfr_px.toFixed(1), pct: grew.rise_pct })}</span>
        : last?.hfr_px != null && <span className="lv-chip" data-chip="hfr">{t('deepsky.chip_hfr', { hfr: last.hfr_px.toFixed(1) })}</span>}
      {!!last && last.stars > 0 && <span className="lv-chip" data-chip="stars">{t('deepsky.chip_stars', { count: last.stars })}</span>}
    </div>
  )
}

/** The chips at the foot of the picture: the cooler, the guiding, the next flip and the room left on the drive (amber when the run does not fit). */
export function FootChips({ c }: { c: PanelCtx }) {
  const status = c.status
  const { data: storage } = useStorage()
  const { check } = useNightPlan(c)
  const now = useBoxNow(status)
  if (!status?.camera) return null
  const cooler = status.camera.cooler
  const temp = cooler?.on ? cooler.temp_c ?? status.camera.temperature_c : status.camera.temperature_c
  const guide = status.guide?.state === 'guiding' ? status.guide.rms_arcsec : null
  const flip = runningNow(status) ? check?.timeline?.find((l) => l.kind === 'flip' && l.t > now) : undefined
  const cur = storage?.current
  const left = cur?.available ? framesLeft(cur, status) : null
  const fp = status.filter_plan?.phase === 'running' ? status.filter_plan : null
  const need = fp ? fp.frames_total - fp.frames_done : status.capture.total ? status.capture.total - status.capture.done : 0
  const tight = !!left && need > 0 && left.frames < need
  return (
    <div className="lv-chips" data-testid="ds-foot-chips">
      {temp != null && <span className="lv-chip" data-chip="cooler">{cooler?.on && cooler.power_pct != null ? t('deepsky.mon.cooler', { temp: temp.toFixed(1), power: Math.round(cooler.power_pct) }) : t('deepsky.chip_temp', { temp: temp.toFixed(1) })}</span>}
      {guide != null && <span className="lv-chip" data-chip="guide">{t('deepsky.mon.guide', { rms: guide.toFixed(2) })}</span>}
      {flip && <span className="lv-chip" data-chip="flip">{t('deepsky.mon.flip_chip', { time: serverTime(flip.t_local) })}</span>}
      {left && cur && <span className={tight ? 'lv-chip warn' : 'lv-chip'} data-chip="space">{t(cur.sd_card ? 'deepsky.mon.space_card' : 'deepsky.mon.space_drive', { count: left.frames })}</span>}
    </div>
  )
}
