import { useEffect, useRef, useState } from 'react'
import { api } from '../../api'
import { t } from '../../i18n'

interface Sample { seq: number; t: number; ra: number | null; dec: number | null; snr: number | null; dither: boolean }
const SPAN_MS = 10 * 60 * 1000
const W = 320, H = 86, RANGE = 2

/** The star guider's recent samples (10 minutes), asked for while the card is on screen; only what is new is asked for again. */
export function useGuideSamples(active: boolean): Sample[] {
  const [samples, setSamples] = useState<Sample[]>([])
  const at = useRef({ since: 0, epoch: '' })
  useEffect(() => {
    if (!active) return
    let live = true
    let timer: ReturnType<typeof setTimeout>
    const tick = async () => {
      try {
        const r = await api<{ epoch: string | number; head: number; samples: Sample[] }>('GET', `/guide/samples?since=${at.current.since}&epoch=${encodeURIComponent(at.current.epoch)}`)
        if (!live) return
        const fresh = String(r.epoch) !== at.current.epoch
        at.current = { since: r.head, epoch: String(r.epoch) }
        if (fresh || r.samples.length) setSamples((old) => { const all = [...(fresh ? [] : old), ...r.samples]; const end = all.length ? all[all.length - 1].t : 0; return all.filter((s) => end - s.t <= SPAN_MS) })
      } catch { /* the next tick */ }
      if (live) timer = setTimeout(tick, 3000)
    }
    void tick()
    return () => { live = false; clearTimeout(timer) }
  }, [active])
  return samples
}

const clamp = (v: number) => Math.max(-RANGE, Math.min(RANGE, v))

/** RA solid and Dec dashed over ten minutes, ±2 arcseconds (shape, not colour alone, tells the two apart). */
export function GuidePlot({ samples }: { samples: Sample[] }) {
  const end = samples.length ? samples[samples.length - 1].t : 0
  const line = (k: 'ra' | 'dec') => samples.filter((s) => s[k] != null).map((s) => `${(W - ((end - s.t) / SPAN_MS) * W).toFixed(1)},${(H / 2 - (clamp(s[k]!) / RANGE) * (H / 2 - 6)).toFixed(1)}`).join(' ')
  return (
    <svg className="mon-plot" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label={t('deepsky.mon.guide_plot')} data-testid="ds-guide-plot" data-samples={samples.length}>
      <line className="mon-zero" x1="0" x2={W} y1={H / 2} y2={H / 2} />
      <polyline className="mon-ra" points={line('ra')} />
      <polyline className="mon-dec" points={line('dec')} />
    </svg>
  )
}

/** The last 70 corrections as dots round the lock position. */
export function Bullseye({ samples }: { samples: Sample[] }) {
  const pts = samples.filter((s) => s.ra != null && s.dec != null).slice(-70)
  return (
    <svg className="mon-bull" viewBox="-35 -35 70 70" width="70" height="70" aria-hidden="true">
      <circle r="33" /><circle r="17" /><path d="M-33 0H33M0 -33V33" />
      {pts.map((s) => <circle key={s.seq} className="dot" cx={(clamp(s.ra!) / RANGE) * 31} cy={(-clamp(s.dec!) / RANGE) * 31} r="1.6" />)}
    </svg>
  )
}
