import { useEffect, useRef, useState } from 'react'
import { t } from '../i18n'
import { formatTime, serverTime } from '../timeofday'

/**
 * The night clock of the top bar (docs/project/deep-sky/visual/02-topbar.html): the box's time, the night from 16:00 to 07:00 with the dark part shaded and a
 * now tick, and "Dark 18:52 – 06:31 · Moon 97 %". The night is `GET /api/sky/night` (read only). Without a site there is only the time.
 */
interface At { t: number; t_local: string }
interface Night { date: string; window: { start: At }; dark: { start: At; end: At }[]; moon: { illuminated: number } }

const AGAIN_MS = 5 * 60_000
const minutesOf = (hhmm: string) => { const [h, m] = hhmm.split(':').map(Number); return h * 60 + m }
const two = (n: number) => String(n).padStart(2, '0')

export function NightClock({ serverMs, connected, band }: { serverMs?: number; connected: boolean; band: boolean }) {
  const [night, setNight] = useState<Night | null>(null)
  const [, tick] = useState(0)
  useEffect(() => {
    let live = true
    const read = async () => {
      try {
        const r = await fetch('/api/sky/night')
        const j = (await r.json()) as Night & { site?: unknown }
        // a refusal (the sky waits for a recording) keeps the answer the page has; a box with no site has no night to draw
        if (live && r.ok) setNight(j.site === null ? null : j)
      } catch { /* the link is down: the last night stays */ }
    }
    void read()
    const h = window.setInterval(() => void read(), AGAIN_MS)
    return () => { live = false; window.clearInterval(h) }
  }, [connected])
  useEffect(() => { const h = window.setInterval(() => tick((n) => n + 1), 10_000); return () => window.clearInterval(h) }, [])

  // the box's clock, carried on by this device's while nothing arrives
  const offset = useRef(0)
  const seen = useRef<number>()
  if (serverMs != null && serverMs !== seen.current) { seen.current = serverMs; offset.current = serverMs - Date.now() }
  const now = (Date.now() + offset.current) / 1000

  const ref = night?.window.start
  const local = ref ? (((Math.floor(minutesOf(ref.t_local) + (now - ref.t) / 60)) % 1440) + 1440) % 1440 : null
  const time = local === null ? formatTime(new Date(now * 1000)) : serverTime(`${two(Math.floor(local / 60))}:${two(local % 60)}`)

  // the band: 16:00 of the evening to 07:00, on the box's clock
  const a = ref ? ref.t + (((16 * 60 - minutesOf(ref.t_local)) + 1440) % 1440) * 60 : 0
  const pct = (x: number) => Math.round(Math.min(Math.max((x - a) / (15 * 3600), 0), 1) * 1000) / 10
  const first = night?.dark[0], last = night?.dark[night.dark.length - 1]
  const sky = first && last
    ? `linear-gradient(90deg, var(--sky-twilight) 0, var(--sky-dark) ${pct(first.start.t)}%, var(--sky-dark) ${pct(last.end.t)}%, var(--sky-twilight) 100%)`
    : undefined
  const percent = night ? String(Math.round(night.moon.illuminated * 100)) : ''
  return (
    <div className="tb-night" data-testid="night-clock" data-tour="night-clock">
      <b data-testid="night-time">{time}</b>
      {band && night && (
        <>
          <span className="tb-band" data-testid="night-band" data-dark={first && last ? `${pct(first.start.t)} ${pct(last.end.t)}` : ''} style={{ background: sky }} aria-hidden="true">
            {now >= a && now <= a + 15 * 3600 && <i data-testid="night-now" style={{ left: `${pct(now)}%` }} />}
          </span>
          <span className="tb-sentence" data-testid="night-sentence">
            {first && last ? t('shell.night_dark', { start: serverTime(first.start.t_local), end: serverTime(last.end.t_local), percent }) : t('shell.night_no_dark', { percent })}
          </span>
        </>
      )}
    </div>
  )
}
