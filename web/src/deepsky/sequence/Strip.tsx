import { useEffect, useState } from 'react'
import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { serverTime } from '../../timeofday'
import { useCheck, usePlans, type CheckDoc, type PlanDoc } from '../plan/api'
import { useHorizonEnd } from '../limits/LimitLine'
import { moonOf } from '../limits/moon'
import { NightStrip, useNight, type Gap } from '../plan/Tonight'

const WAIT_MIN_S = 600

/** The waits of the night as the check placed the targets: from the dark (or the target before) to the next start, with why. */
export function gapsOf(doc: PlanDoc | null, check: CheckDoc | null, behind?: string): Gap[] {
  if (!doc || !check) return []
  const placed = check.targets.filter((x) => x.start && x.end).sort((a, b) => a.start!.t - b.start!.t)
  const out: Gap[] = []
  let at = check.dark?.start.t ?? null
  for (const [i, x] of placed.entries()) {
    const target = doc.form.targets.find((y) => y.id === x.id)
    if (at !== null && x.start!.t - at >= WAIT_MIN_S) {
      const near = [...check.blocking, ...check.warnings].some((w) => w.target_id === x.id && /\.moon_(near|bright|up)$/.test(w.key)) || (moonOf(target?.constraints) !== 'none' && target?.start?.rule !== 'at_time')
      const begin = i === 0 ? doc.form.start?.at_local : null
      const label = target?.start?.rule === 'at_time' && target.start.at_local ? t('seq.strip.wait_time', { time: serverTime(target.start.at_local) })
        : near ? t('seq.strip.wait_moon')
        : target?.start?.rule === 'when_up' || [...check.warnings].some((w) => w.target_id === x.id && w.key.endsWith('.waits_for_rise')) ? t('seq.strip.wait_up')
        : begin ? t('seq.strip.wait_time', { time: serverTime(begin) })
        : t('seq.strip.wait')
      out.push({ from: at, to: x.start!.t, label })
    }
    at = x.end!.t
  }
  // the dark left after a target the horizon ended says what took it
  const last = placed[placed.length - 1]
  if (last?.reason === 'horizon' && behind && check.dark && check.dark.end.t - last.end!.t >= WAIT_MIN_S) out.push({ from: last.end!.t, to: check.dark.end.t, label: t('limits.gap_free', { stretch: behind }) })
  return out
}

/** The night strip on top of the Night: the one strip of the app, with the waits as dashed gaps and their reason. */
export function Strip({ c }: { c: PanelCtx }) {
  const p = usePlans()
  const recording = !!c.status && c.status.capture.state !== 'idle'
  const check = useCheck(recording)
  const [read, again] = useNight(p.doc?.night ?? null, recording)
  const lastPlaced = check?.targets.filter((x) => x.end).sort((a, b) => a.end!.t - b.end!.t).slice(-1)[0]
  const behind = useHorizonEnd(check, p.doc?.form.targets.find((x) => x.id === lastPlaced?.id) ?? null)?.name
  const [now, setNow] = useState(() => Date.now() / 1000)
  useEffect(() => { const h = window.setInterval(() => setNow(Date.now() / 1000), 60_000); return () => window.clearInterval(h) }, [])
  return (
    <section className="night-strip" data-testid="night-strip" aria-label={t('seq.night.strip')}>
      {read.kind === 'loading' && <p className="hint-text" role="status" data-testid="tn-loading">{t('plan.tonight.loading')}</p>}
      {read.kind === 'nosite' && <p className="hint-text" data-testid="tn-no-site">{t('plan.tonight.no_site')}</p>}
      {read.kind === 'failed' && <p className="hint-text" role="alert">{read.text} <button type="button" data-testid="tn-again" onClick={again}>{t('plan.tonight.again')}</button></p>}
      {read.kind === 'night' && <div className="tn" data-testid="tn" data-night={read.night.date}><NightStrip n={read.night} check={check} doc={p.doc} now={now} names gaps={gapsOf(p.doc, check, behind)} /></div>}
    </section>
  )
}
