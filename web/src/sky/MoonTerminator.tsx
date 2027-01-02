import { useEffect, useState } from 'react'
import { fmtNumber, hasKey, t } from '../i18n'
import { useMapOffset } from './mapTime'

/**
 * On the terminator (#1390): the Moon's features near the line of sunrise or sunset, best first, from `GET /api/sky/moon` (the Sun's selenographic
 * colongitude, Meeus chapter 53; the places and sizes are the IAU Gazetteer's, the one-line descriptions are ours, `moon.feature.<slug>`). It follows
 * the map's time. The drawing is the Moon with north up (the libration in latitude and the tilt of the sky are left out) and the features as numbers.
 */
interface Feature { name: string; kind: string; lat_deg: number; lon_deg: number; diameter_km: number; sun_alt_deg: number; rising: boolean; best: boolean }
interface MoonAnswer { t: number; subsolar_lon_deg: number; subearth_lon_deg: number; terminator: 'sunrise' | 'sunset'; moon: { illuminated: number; waxing: boolean }; features: Feature[] }

const ROWS = 6
export const featureSlug = (n: string) => n.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '')
/** A text the page has for a key, or an empty one (a feature without a description, a kind without a word) without a warning. */
const own = (k: string) => (hasKey(k) ? t(k) : '')
const rad = (d: number) => (d * Math.PI) / 180

/** The lit part of the disc (radius r, centred on 0,0) as an SVG path: the limb on the lit side and the terminator as half an ellipse. */
export function litPath(subsolarLon: number, subearthLon: number, r: number): string {
  const d = ((((subsolarLon - subearthLon) % 360) + 540) % 360) - 180 // -180..180
  const side = Math.sin(rad(d)) >= 0 ? 1 : -1
  const rx = Math.abs(Math.cos(rad(d))) * r
  const gibbous = Math.abs(d) < 90
  const limbSweep = side === 1 ? 1 : 0
  // back along the terminator: through the dark side for a gibbous Moon, through the lit side for a crescent
  const backSweep = gibbous ? limbSweep : 1 - limbSweep
  return `M 0 ${-r} A ${r} ${r} 0 0 ${limbSweep} 0 ${r} A ${rx.toFixed(2)} ${r} 0 0 ${backSweep} 0 ${-r} Z`
}
/** Where a place is on the disc (orthographic, sub-Earth point at the centre), or null behind the limb. East is to the right, north up. */
export function discPoint(lat: number, lon: number, subearthLon: number, r: number): { x: number; y: number } | null {
  const dl = rad(lon - subearthLon), la = rad(lat)
  if (Math.cos(la) * Math.cos(dl) <= 0) return null
  return { x: r * Math.cos(la) * Math.sin(dl), y: -r * Math.sin(la) }
}

function Drawing({ a, rows }: { a: MoonAnswer; rows: Feature[] }) {
  const R = 52
  return (
    <svg className="mt-disc" viewBox="-60 -60 120 120" width="120" height="120" role="img" aria-label={t('moon.term.drawing')} data-testid="moon-disc">
      <circle r={R} className="mt-dark" />
      <path d={litPath(a.subsolar_lon_deg, a.subearth_lon_deg, R)} className="mt-lit" data-testid="moon-lit" />
      <circle r={R} className="mt-rim" />
      {rows.map((f, i) => {
        const p = discPoint(f.lat_deg, f.lon_deg, a.subearth_lon_deg, R)
        return p ? <g key={f.name} transform={`translate(${p.x.toFixed(1)} ${p.y.toFixed(1)})`}><circle r="8.5" className="mt-mark" /><text className="mt-num" textAnchor="middle" dy="4.2">{i + 1}</text></g> : null
      })}
    </svg>
  )
}

export function MoonTerminator({ openByProfile }: { openByProfile: boolean }) {
  const [chosen, setChosen] = useState<boolean | null>(null)
  const open = chosen ?? openByProfile
  const offset = useMapOffset()
  const [a, setA] = useState<MoonAnswer | null>(null)
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    if (!open) return
    const ctl = new AbortController()
    const h = window.setTimeout(() => {
      const at = Math.floor(Date.now() / 1000) + offset
      fetch(`/api/sky/moon?t=${at}&limit=${ROWS}`, { signal: ctl.signal })
        .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
        .then((j: MoonAnswer) => { if (!ctl.signal.aborted) { setA(j); setFailed(false) } })
        .catch(() => { if (!ctl.signal.aborted) setFailed(true) })
    }, offset === 0 ? 0 : 250)
    return () => { ctl.abort(); window.clearTimeout(h) }
  }, [open, offset])
  const rows = a?.features.slice(0, ROWS) ?? []
  return (
    <section className="mt" data-testid="moon-terminator" data-open={open ? '' : undefined}>
      <button type="button" className="mt-head" aria-expanded={open} onClick={() => setChosen(!open)} data-testid="moon-terminator-toggle">
        <b>{t(offset !== 0 ? 'moon.term.title_map' : 'moon.term.title')}</b>
        <span aria-hidden="true">{open ? '\u25be' : '\u25b8'}</span>
      </button>
      {!open && <p className="hint-text" data-why="" data-testid="moon-terminator-why">{t('moon.term.folded')}</p>}
      {open && (
        <div className="mt-body">
          {failed && !a && <p className="hint-text" role="alert">{t('moon.term.failed')}</p>}
          {a && (
            <>
              <p className="hint-text mt-line" data-testid="moon-terminator-line">{t(a.terminator === 'sunrise' ? 'moon.term.sunrise' : 'moon.term.sunset', { pct: Math.round(a.moon.illuminated * 100) })}</p>
              <div className="mt-grid">
                <Drawing a={a} rows={rows} />
                {rows.length === 0 ? <p className="hint-text" data-testid="moon-terminator-none">{t('moon.term.none')}</p> : (
                  <ol className="mt-list">
                    {rows.map((f, i) => {
                      const key = `moon.feature.${featureSlug(f.name)}`
                      const kind = own(`moon.kind.${f.kind}`) || f.kind
                      const about = own(key)
                      return (
                        <li key={f.name} data-testid="moon-feature" data-best={f.best ? '' : undefined}>
                          <span className="mt-n" aria-hidden="true">{i + 1}</span>
                          <span className="mt-what">
                            <b>{f.name}</b>
                            <small>{about || t('moon.term.size', { kind, km: fmtNumber(Math.round(f.diameter_km)) })}</small>
                            <small className={f.best ? 'mt-best' : undefined}>{f.sun_alt_deg < 0 ? t('moon.term.dark') : f.best ? t('moon.term.best', { alt: Math.round(f.sun_alt_deg) }) : t('moon.term.light', { alt: Math.round(f.sun_alt_deg) })}</small>
                          </span>
                        </li>
                      )
                    })}
                  </ol>
                )}
              </div>
              <p className="hint-text mt-source">{t('moon.term.source')}</p>
            </>
          )}
        </div>
      )}
    </section>
  )
}
