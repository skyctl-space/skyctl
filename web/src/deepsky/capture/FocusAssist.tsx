import { useEffect, useRef, useState } from 'react'
import { Term } from '../../components/Term'
import { api, type StarSize, type Status } from '../../api'
import { InlineConfirm } from '../../components/InlineConfirm'
import { starSizeOff } from '../../components/StarSize'
import { ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { StillButton } from '../../components/StillButton'

const KEEP = 20

/** The star size of the latest finished picture, read every few seconds while Focus assist is on (no extra exposure: the server measures the picture it has), and the HFR of the last pictures for the trend. */
export function useFocusAssist(status: Status | null, on: boolean) {
  const off = starSizeOff(status)
  const [last, setLast] = useState<StarSize | null>(null)
  const [trend, setTrend] = useState<number[]>([])
  const seq = useRef(-1)
  useEffect(() => {
    if (!on || off) return
    let live = true
    let timer: ReturnType<typeof setTimeout>
    const tick = async () => {
      try {
        const s = await api<StarSize>('GET', '/focus/star-size')
        if (!live) return
        setLast(s)
        if (s.measured && s.picture_seq !== seq.current) { seq.current = s.picture_seq; setTrend((a) => [...a, s.hfr_px].slice(-KEEP)) }
      } catch { /* no picture yet: the next try */ }
      if (live) timer = setTimeout(tick, 4000)
    }
    void tick()
    return () => { live = false; clearTimeout(timer) }
  }, [on, off])
  useEffect(() => { if (!on) { setLast(null); setTrend([]); seq.current = -1 } }, [on])
  return { off, last, trend }
}

function Trend({ values }: { values: number[] }) {
  const lo = Math.min(...values), hi = Math.max(...values), span = hi - lo || 1
  const x = (i: number) => (values.length < 2 ? 50 : (100 * i) / (values.length - 1))
  const y = (v: number) => 22 - (20 * (v - lo)) / span
  const label = t('deepsky.fa_trend', { count: values.length, first: values[0].toFixed(2), last: values[values.length - 1].toFixed(2) })
  return (
    <svg className="fa-trend" viewBox="0 0 100 24" preserveAspectRatio="none" role="img" aria-label={label} data-testid="ds-fa-trend">
      <polyline points={values.map((v, i) => `${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(' ')} fill="none" stroke="currentColor" strokeWidth="1.5" vectorEffect="non-scaling-stroke" />
    </svg>
  )
}

/** What lies on the picture while Focus assist is on: the HFR and the star count of the last finished frame and the short trend. The server sends one number for the picture, not the stars' places, so no boxes are drawn (panels.md, open question). */
export function FocusOverlay({ assist }: { assist: ReturnType<typeof useFocusAssist> }) {
  const { last, trend } = assist
  return (
    <div className="lv-chip fa-chip" role="status" aria-live="polite" data-testid="ds-fa">
      {!last ? <span>{t('deepsky.fa_measuring')}</span>
        : last.measured ? <span data-testid="ds-fa-hfr">{t('deepsky.fa_hfr', { value: last.hfr_px.toFixed(2), count: last.stars })}</span>
        : <span data-testid="ds-fa-none">{t('deepsky.fa_none')}</span>}
      {trend.length > 1 && <Trend values={trend} />}
    </div>
  )
}

/** The two controls: Focus assist (the overlay) and the focus loop (the existing autofocus on stars), which moves the focuser and so waits for a pause between frames. */
export function FocusControls({ status, assist, on, setOn }: { status: Status | null; assist: ReturnType<typeof useFocusAssist>; on: boolean; setOn: (v: boolean) => void }) {
  const act = useAction()
  const [ask, setAsk] = useState(false)
  const run = status?.star_focus
  const running = run?.phase === 'running'
  const exposing = !!status && status.capture.state !== 'idle'
  const f = status?.focuser
  const still = !!status?.camera?.manual_exposure
  const why = exposing ? t('deepsky.fa_loop_why_sequence') : !f ? t('deepsky.focus_no_focuser') : !still ? t('deepsky.centre_why_still') : null
  return (
    <>
      <button type="button" data-testid="ds-fa-toggle" aria-pressed={on && !assist.off} disabled={!!assist.off} aria-describedby={assist.off ? 'ds-fa-why' : undefined} onClick={() => setOn(!on)}>{t('deepsky.fa_toggle')}</button>
      <Term id="focus-assist"><></></Term>
      {running ? (
        <button type="button" className="rescue stop" data-testid="ds-fa-stop" onClick={() => void act.run(() => api('POST', '/night/autofocus/stop'))}>{t('deepsky.focus_stop')}</button>
      ) : ask ? (
        <InlineConfirm label={t('deepsky.fa_loop')} text={t('deepsky.focus_ask')} action={t('deepsky.focus_start')} onCancel={() => setAsk(false)} onConfirm={() => { setAsk(false); void act.run(() => api('POST', '/night/autofocus', {})) }} />
      ) : (
        <button type="button" data-testid="ds-fa-loop" disabled={!!why || act.busy} aria-describedby={why ? 'ds-fa-loop-why' : undefined} onClick={() => setAsk(true)}>{t('deepsky.fa_loop')}</button>
      )}
      {running && run && <span className="hint-text" role="status">{t('deepsky.focus_running', { done: run.points.length, total: run.planned })}</span>}
      {assist.off && <p className="hint-text" id="ds-fa-why" data-why="">{assist.off}</p>}
      {why && !running && <p className="hint-text" id="ds-fa-loop-why" data-why="">{why}</p>}
      {!still && !!f && !running && <StillButton status={status} />}
      <ErrorLine error={act.err} />
    </>
  )
}

export const ZOOMS = [2, 4, 8] as const
export type Zoom = (typeof ZOOMS)[number]
const SIDE = 128

/** The brightest star of a picture: the 4 x 4 block with the most light (a hot pixel alone does not win), then the centre of light around it. Null when the picture is flat. */
export function brightestStar(data: Uint8ClampedArray, w: number, h: number): { x: number; y: number } | null {
  const B = 4, bw = Math.floor(w / B), bh = Math.floor(h / B)
  let best = -1, bx = 0, by = 0, total = 0
  for (let j = 0; j < bh; j++) for (let i = 0; i < bw; i++) {
    let sum = 0
    for (let y = j * B; y < j * B + B; y++) for (let x = i * B; x < i * B + B; x++) sum += data[(y * w + x) * 4 + 1]
    total += sum
    if (sum > best) { best = sum; bx = i; by = j }
  }
  if (best < 0 || best < (total / (bw * bh)) * 3 || best < B * B * 40) return null
  const cx = bx * B + B / 2, cy = by * B + B / 2
  let sx = 0, sy = 0, sw = 0
  for (let y = Math.max(0, cy - 8); y < Math.min(h, cy + 8); y++) for (let x = Math.max(0, cx - 8); x < Math.min(w, cx + 8); x++) {
    const v = data[(y * w + x) * 4 + 1]
    const wt = v * v
    sx += x * wt; sy += y * wt; sw += wt
  }
  return sw > 0 ? { x: sx / sw, y: sy / sw } : { x: cx, y: cy }
}

/** A magnified crop of the preview around its brightest star: the latest preview frame (`/snapshot.jpg`, already on the box, nothing is exposed) read every 2 s, cropped here. Read only: no camera or mount command. */
export function StarZoom({ zoom }: { zoom: Zoom }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const [state, setState] = useState<'wait' | 'none' | 'found'>('wait')
  useEffect(() => {
    let live = true
    let timer: ReturnType<typeof setTimeout>
    const tick = async () => {
      try {
        const r = await fetch(`/snapshot.jpg?t=${Date.now()}`, { cache: 'no-store' })
        if (!r.ok) throw new Error('no picture')
        const bmp = await createImageBitmap(await r.blob())
        if (!live) return
        const full = document.createElement('canvas')
        full.width = bmp.width; full.height = bmp.height
        const fx = full.getContext('2d', { willReadFrequently: true })!
        fx.drawImage(bmp, 0, 0)
        const star = brightestStar(fx.getImageData(0, 0, bmp.width, bmp.height).data, bmp.width, bmp.height)
        const cv = canvas.current
        if (star && cv) {
          const side = SIDE / zoom
          const sx = Math.min(Math.max(0, Math.round(star.x - side / 2)), Math.max(0, bmp.width - side))
          const sy = Math.min(Math.max(0, Math.round(star.y - side / 2)), Math.max(0, bmp.height - side))
          const cx = cv.getContext('2d')!
          cx.imageSmoothingEnabled = false
          cx.drawImage(bmp, sx, sy, side, side, 0, 0, SIDE, SIDE)
        }
        bmp.close()
        setState(star ? 'found' : 'none')
      } catch { if (live) setState('wait') }
      if (live) timer = setTimeout(tick, 2000)
    }
    void tick()
    return () => { live = false; clearTimeout(timer) }
  }, [zoom])
  return (
    <div className="lv-chip fa-zoom" data-testid="ds-fa-zoom" data-level={zoom} data-state={state} role="group" aria-label={t('deepsky.fa_zoom_label', { level: zoom })}>
      <canvas ref={canvas} width={SIDE} height={SIDE} hidden={state !== 'found'} aria-hidden="true" />
      {state === 'wait' && <span>{t('deepsky.fa_zoom_wait')}</span>}
      {state === 'none' && <span>{t('deepsky.fa_zoom_none')}</span>}
    </div>
  )
}

/** The zoom level of the star zoom: 2, 4 or 8 times; shown while Focus assist is on. */
export function ZoomLevels({ zoom, setZoom }: { zoom: Zoom; setZoom: (z: Zoom) => void }) {
  return (
    <div className="seg" role="radiogroup" aria-label={t('deepsky.fa_zoom')} data-testid="ds-fa-zoom-levels">
      {ZOOMS.map((z) => <button key={z} type="button" role="radio" aria-checked={zoom === z} className={zoom === z ? 'on' : ''} onClick={() => setZoom(z)}>{t('deepsky.fa_zoom_x', { level: z })}</button>)}
    </div>
  )
}
