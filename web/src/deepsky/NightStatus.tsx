import { baseId } from './mosaic/model'
import { useEffect, useState } from 'react'
import type { Status, StorageInfo } from '../api'
import { useExposureProgress } from '../components/LongExposure'
import { t } from '../i18n'
import { objectCard } from '../sky/skyApi'
import { formatTime } from '../timeofday'
import { runSentence } from './capture/RunState'
import { useBoxNow } from './monitor/data'
import { usePlans } from './plan/api'
import { activeRun } from './plan/run'
import { useNight } from './plan/Tonight'
import './nightstatus.css'

const size = (bytes: number) => (bytes >= 1e12 ? t('deepsky.rig.tb', { n: (bytes / 1e12).toFixed(2) }) : t('deepsky.rig.gb', { n: Math.round(bytes / 1e9) }))

/** How far the Moon is from the run's target, in degrees; null with no run, or when the box does not say (the sky waits during some recordings). */
function useMoonAway(status: Status | null): number | null {
  const run = activeRun(status)
  const { doc } = usePlans()
  const id = run && doc?.id === run.plan_id ? doc.form.targets.find((x) => x.id === (run.target_id ? baseId(run.target_id) : null))?.object.id ?? null : null
  const [away, setAway] = useState<{ id: string; deg: number } | null>(null)
  useEffect(() => {
    if (!id) return
    const stop = new AbortController()
    const read = () => void objectCard(id, stop.signal).then((r) => { if (r.ok && r.value.visibility) setAway({ id, deg: r.value.visibility.moon.separation_deg }) })
    read()
    const h = window.setInterval(read, 5 * 60_000)
    return () => { stop.abort(); window.clearInterval(h) }
  }, [id])
  return away && away.id === id ? Math.round(away.deg) : null
}

/**
 * The deep-sky status bar (design/deepsky.md, `cohesion/01-monitor`): the run sentence, guiding and the Moon at the left; free space, the clock and the box at the
 * right, before the version. It only reports; a fact the box does not have is left out. A message takes the left part while there is one.
 */
export function useNightStatus(status: Status | null, storage: StorageInfo | null) {
  const progress = useExposureProgress(status)
  const [read] = useNight(null, !!status && status.capture.state !== 'idle')
  const away = useMoonAway(status)
  const now = useBoxNow(status)
  const running = !!activeRun(status) || (!!status && status.capture.state !== 'idle')
  const g = status?.guide
  const guiding = !status?.guide_camera || !g || g.state === 'idle' ? null
    : g.assistant ? (g.assistant.phase === 'backlash' ? t('deepsky.ga.sbar_backlash') : t('deepsky.ga.sbar_measuring', { n: Math.round(g.assistant.seconds / 60) }))
    : g.state === 'guiding' && g.rms_arcsec != null ? t('deepsky.sbar.guiding', { rms: g.rms_arcsec.toFixed(2) })
    : t(`deepsky.guiding.state_${g.state}`)
  const percent = read.kind === 'night' ? Math.round(read.night.moon.illuminated * 100) : null
  const moon = percent == null ? null : away == null ? t('deepsky.sbar.moon', { percent }) : t('deepsky.sbar.moon_away', { percent, degrees: away })
  const free = storage?.available && storage.free != null ? t('deepsky.sbar.free', { size: size(storage.free) }) : null
  return {
    sentence: status && running ? runSentence(status, progress) : null,
    idle: (
      <>
        {guiding && <span className="sb-fact" data-fact="guiding">{guiding}</span>}
        {moon && <span className="sb-fact" data-fact="moon">{moon}</span>}
      </>
    ),
    end: status && (
      <span className="sb-end">
        {free && <span className="sb-fact" data-fact="free">{free}</span>}
        <span className="sb-fact" data-fact="clock">{formatTime(new Date(now * 1000))}</span>
        {status.box?.name && <span className="sb-fact sb-box" data-fact="box">{status.box.name}</span>}
      </span>
    ),
  }
}
