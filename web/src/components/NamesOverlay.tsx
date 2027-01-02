import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { t } from '../i18n'
import { formatTime } from '../timeofday'
import { useCard } from '../pictureCard'
import { PictureCard } from './PictureCard'
import { RangeField, Switch } from './ui'

/**
 * Names on the picture (docs/project/live-overlay-design-2026-12-31.md): Jupiter's moons named over the live picture. A DISPLAY layer like the Sun outline:
 * an SVG over the picture, never in the stream, a recording or a Snap, and nothing that acts reads it.
 *
 * The server sends each moon as an offset on the sky in the planet's radii (`GET /api/overlay`, asked every 5 s while the layer is on and never while it is
 * off); the page places it on EVERY render from the tracker's disc (`status.sun`, the one model of the disc) and the orientation, so the names follow the
 * disc between two answers. Text is 12 screen pixels at every zoom, with a halo.
 */
export interface OverlayMoon { name: string; state: 'clear' | 'transit' | 'behind' | 'eclipsed'; east_radii: number; north_radii: number; shadow: { east_radii: number; north_radii: number } | null }
export interface OverlayFeature { name: string; kind: string; diameter_km: number; east_radii: number; north_radii: number; state: 'terminator' | 'lit'; region: boolean; rank: number }
export interface OverlayRings { b_deg: number; pole_pa_deg: number; outer_radii: number }
export interface OverlayMars { cm_west_deg: number; tilt_deg: number; pole_pa_deg: number; illuminated_pct: number; phase_deg: number }
export interface OverlayEvent { kind: 'transit' | 'shadow'; moon: string; ends_unix: number }
export interface OverlayChip { key: string; body?: string }
export interface OverlayAnswer {
  body: string | null
  body_source: string | null
  orientation: { north_deg: number; mirrored: boolean; source: string; known: boolean }
  moons: OverlayMoon[]
  features?: OverlayFeature[]
  rings?: OverlayRings | null
  mars?: OverlayMars | null
  events: OverlayEvent[]
  chips: OverlayChip[]
}

const KEY_BODY = 'skyctl.names.body'
const KEY_NORTH = 'skyctl.names.north'
export const PLANETS = ['jupiter', 'saturn', 'mars', 'venus', 'mercury', 'uranus', 'neptune']
function bodyName(b: string): string {
  switch (b) {
    case 'saturn': return t('overlay.body_saturn')
    case 'mars': return t('overlay.body_mars')
    case 'venus': return t('overlay.body_venus')
    case 'mercury': return t('overlay.body_mercury')
    case 'uranus': return t('overlay.body_uranus')
    case 'neptune': return t('overlay.body_neptune')
    default: return t('overlay.body_jupiter')
  }
}

/** The person's one-time answer to "which way is north?", kept in this browser per optical setup and per side of the pier (the camera turns with the telescope). */
export interface NorthAnswer { north_deg: number; mirrored: boolean }
const sideOf = (status: Status | null) => { const h = status?.mount?.pointing?.hour_angle_h; return h == null ? 'any' : h > 0 ? 'west' : 'east' }
const answerKey = (status: Status | null) => `${KEY_NORTH}|${status?.rig?.setup ?? 'default'}|${sideOf(status)}`
const readAnswer = (key: string): NorthAnswer | null => {
  try { const v = JSON.parse(localStorage.getItem(key) ?? 'null'); return v && Number.isFinite(v.north_deg) ? { north_deg: v.north_deg, mirrored: !!v.mirrored } : null } catch { return null }
}

export function useNames(status: Status | null, on: boolean) {
  const key = answerKey(status)
  const [answer, setAnswerState] = useState<NorthAnswer | null>(() => readAnswer(key))
  const [pick, setPickState] = useState(() => { try { return localStorage.getItem(KEY_BODY) ?? '' } catch { return '' } })
  useEffect(() => { setAnswerState(readAnswer(key)) }, [key])
  const [ans, setAns] = useState<OverlayAnswer | null>(null)
  const live = on && (status?.profile === 'planet' || status?.profile === 'moon')
  useEffect(() => {
    if (!live) { setAns(null); return }
    let alive = true
    const q = new URLSearchParams()
    // the person's answer is the last of the orientation's sources: the server uses the calibration, the rotator or a solve before it
    if (answer) { q.set('top_pa_deg', String(answer.mirrored ? (360 - answer.north_deg) % 360 : answer.north_deg)); if (answer.mirrored) q.set('mirrored', '1') }
    if (pick) q.set('body', pick)
    const ask = () => api<OverlayAnswer>('GET', `/overlay${q.size ? `?${q}` : ''}`).then((a) => { if (alive) setAns(a) }).catch(() => { if (alive) setAns(null) })
    ask()
    const id = window.setInterval(ask, 5000)
    return () => { alive = false; window.clearInterval(id) }
  }, [live, answer, pick])
  const setAnswer = (a: NorthAnswer | null) => { setAnswerState(a); try { if (a) localStorage.setItem(key, JSON.stringify(a)); else localStorage.removeItem(key) } catch { /* private mode */ } }
  const setPick = (b: string) => { setPickState(b); try { localStorage.setItem(KEY_BODY, b) } catch { /* private mode */ } }
  return { ans: live ? ans : null, answer, setAnswer, pick, setPick }
}

/** A sky offset (east, north) in disc radii to a pixel step (y down), for north at `northDeg` clockwise from the top: the maths of `skyctl_sky::overlay`. */
export function toScreen(northDeg: number, mirrored: boolean, east: number, north: number): [number, number] {
  const pa = Math.atan2(east, north)
  const len = Math.hypot(east, north)
  const phi = (northDeg * Math.PI) / 180 + (mirrored ? pa : -pa)
  return [len * Math.sin(phi), -len * Math.cos(phi)]
}

export function NamesSvg({ status, ans, W, H, zoom = 1, density = 'few' }: { status: Status | null; ans: OverlayAnswer | null; W: number; H: number; zoom?: number; density?: 'few' | 'more' }) {
  const ref = useRef<SVGSVGElement>(null)
  const [k, setK] = useState(W / 560) // frame pixels per screen pixel
  useLayoutEffect(() => {
    const w = ref.current?.getBoundingClientRect().width
    if (w && Math.abs(W / w - k) > 1e-3) setK(W / w)
  })
  const disc = status?.sun
  if (!ans || !disc || (!ans.moons.length && !ans.features?.length && !ans.mars)) return null
  const o = ans.orientation
  const r = disc.radius
  const at = (e: number, n: number): [number, number] => { const [dx, dy] = toScreen(o.north_deg, o.mirrored, e, n); return [disc.pos.x + dx * r, disc.pos.y + dy * r] }
  const inside = (p: [number, number]) => p[0] >= 0 && p[0] <= W && p[1] >= 0 && p[1] <= H
  if (ans.features?.length) return <FeatureNames svgRef={ref} features={ans.features} at={at} inside={inside} disc={disc} W={W} H={H} k={k} zoom={zoom} density={density} />
  const dim = o.known ? 1 : 0.55 // before north is known the moons are drawn dimmed: "north assumed"
  // names never overlap: two moons close together get their names stacked, the lower one pushed down a line
  const labelY = new Map<string, number>()
  const placed: [number, number][] = []
  for (const m of [...ans.moons].sort((a, b) => at(a.east_radii, a.north_radii)[1] - at(b.east_radii, b.north_radii)[1])) {
    const p = at(m.east_radii, m.north_radii)
    let y = p[1] + 17 * k
    while (placed.some(([x0, y0]) => Math.abs(x0 - p[0]) < 100 * k && Math.abs(y0 - y) < 15 * k)) y += 15 * k
    placed.push([p[0], y]); labelY.set(m.name, y)
  }
  // Saturn's rings: the outer edge of the A ring as a thin ellipse, its tilt B and its axis's position angle from the server
  const ringPath = (() => {
    const g = ans.rings
    if (!g) return null
    const pa = (g.pole_pa_deg * Math.PI) / 180, sb = Math.sin((g.b_deg * Math.PI) / 180)
    const pts = Array.from({ length: 73 }, (_, i) => {
      const th = (i * 5 * Math.PI) / 180, x = g.outer_radii * Math.cos(th), y = g.outer_radii * sb * Math.sin(th)
      return at(x * Math.cos(pa) + y * Math.sin(pa), -x * Math.sin(pa) + y * Math.cos(pa))
    })
    return `M${pts.map((p) => `${p[0].toFixed(1)} ${p[1].toFixed(1)}`).join('L')}Z`
  })()
  // Mars: its axis through the disc (the central meridian runs along it), N at the north end, the pole itself when it is tipped toward us
  const mars = ans.mars
  const axis = (f: number): [number, number] => { const pa = ((mars?.pole_pa_deg ?? 0) * Math.PI) / 180; return at(Math.sin(pa) * f, Math.cos(pa) * f) }
  return (
    <svg ref={ref} viewBox={`0 0 ${W} ${H}`} preserveAspectRatio={t('liveview.xmidymid_meet')} className="names-overlay" data-testid="names-overlay" data-north-known={o.known ? '1' : '0'} aria-hidden="true">
      {ringPath && <path className="mk" data-testid="names-rings" d={ringPath} strokeWidth={k} opacity={0.7 * dim} />}
      {mars && (
        <g data-testid="names-mars-axis" opacity={dim}>
          <path className="mk" d={`M${axis(-1).join(' ')}L${axis(1).join(' ')}`} strokeWidth={k} strokeDasharray={`${4 * k} ${4 * k}`} />
          {mars.tilt_deg > 0 && <circle className="mk" cx={axis(Math.cos((mars.tilt_deg * Math.PI) / 180))[0]} cy={axis(Math.cos((mars.tilt_deg * Math.PI) / 180))[1]} r={4 * k} strokeWidth={1.2 * k} />}
          <text x={axis(1.14)[0]} y={axis(1.14)[1] + 4 * k} fontSize={12 * k} strokeWidth={3 * k} textAnchor="middle">{t('overlay.mars_north')}</text>
          <text x={axis(-1.3)[0]} y={axis(-1.3)[1] + 4 * k} fontSize={12 * k} strokeWidth={3 * k} textAnchor="middle">{t('overlay.mars_cm', { cm: Math.round(mars.cm_west_deg) })}</text>
        </g>
      )}
      {ans.moons.map((m) => {
        const p = at(m.east_radii, m.north_radii)
        const hidden = m.state === 'behind' || m.state === 'eclipsed'
        const sh = m.shadow ? at(m.shadow.east_radii, m.shadow.north_radii) : null
        const label = m.state === 'transit' ? t('overlay.moon_transit', { name: m.name }) : m.state === 'behind' ? t('overlay.moon_behind', { name: m.name }) : m.state === 'eclipsed' ? t('overlay.moon_eclipsed', { name: m.name }) : m.name
        const op = dim * (hidden ? 0.6 : 1)
        if (!inside(p)) {
          // an arrow on the picture's edge toward a moon that is out of the frame, with its distance in radii
          const dx = p[0] - disc.pos.x, dy = p[1] - disc.pos.y, len = Math.hypot(dx, dy) || 1
          const m0 = 24 * k
          const s = Math.min(dx > 0 ? (W - m0 - disc.pos.x) / dx : dx < 0 ? (m0 - disc.pos.x) / dx : Infinity, dy > 0 ? (H - m0 - disc.pos.y) / dy : dy < 0 ? (m0 - disc.pos.y) / dy : Infinity)
          const ax = disc.pos.x + dx * s, ay = disc.pos.y + dy * s, ux = dx / len, uy = dy / len
          const radii = Math.round(Math.hypot(m.east_radii, m.north_radii))
          return (
            <g key={m.name} data-testid={`name-${m.name}`} data-state="outside" opacity={op}>
              <path className="fillmk" d={`M${ax + ux * 10 * k} ${ay + uy * 10 * k}L${ax - uy * 6 * k} ${ay + ux * 6 * k}L${ax + uy * 6 * k} ${ay - ux * 6 * k}Z`} />
              <text x={ax - ux * 16 * k} y={ay - uy * 16 * k + 4 * k} fontSize={12 * k} strokeWidth={3 * k} textAnchor={ux > 0.3 ? 'end' : ux < -0.3 ? 'start' : 'middle'}>{t('overlay.moon_outside', { name: m.name, radii })}</text>
            </g>
          )
        }
        const left = p[0] < disc.pos.x
        return (
          <g key={m.name} data-testid={`name-${m.name}`} data-state={m.state} data-x={p[0].toFixed(1)} data-y={p[1].toFixed(1)} opacity={op}>
            {sh && inside(sh) && (
              <g data-testid={`shadow-${m.name}`}>
                <circle className="shmk" cx={sh[0]} cy={sh[1]} r={3 * k} strokeWidth={k} />
                <text x={sh[0]} y={sh[1] - 8 * k} fontSize={12 * k} strokeWidth={3 * k} textAnchor="middle">{t('overlay.moon_shadow', { name: m.name })}</text>
              </g>
            )}
            <circle className="mk" cx={p[0]} cy={p[1]} r={6 * k} strokeWidth={1.2 * k} strokeDasharray={hidden ? `${2 * k} ${2 * k}` : undefined} />
            {m.state === 'transit' && <path className="mk" d={`M${p[0]} ${p[1]}L${p[0] + (left ? -1 : 1) * 14 * k} ${labelY.get(m.name)! - 4 * k}`} strokeWidth={k} />}
            <text x={p[0] + (left ? -9 : 9) * k} y={labelY.get(m.name) ?? p[1] + 17 * k} fontSize={12 * k} strokeWidth={3 * k} textAnchor={left ? 'end' : 'start'}>{label}</text>
          </g>
        )
      })}
    </svg>
  )
}

/** How many names the Moon may carry at zoom 1 (design 4): 8 on a phone, 20 on a larger screen; the budget grows with the picture area the person zooms into. */
export function nameBudget(phone: boolean, zoom: number): number { return Math.round((phone ? 8 : 20) * Math.max(1, zoom) ** 2) }
/** Which features the density keeps: Few is the ones near the terminator and the regions (maria, sinus, lacus, palus), More adds the rest; below zoom 2 only features of 20 km and more. */
export function keepFeature(f: OverlayFeature, density: 'few' | 'more', zoom: number): boolean {
  if (zoom < 2 && f.diameter_km < 20) return false
  return density === 'more' || f.state === 'terminator' || f.region
}

interface FeatureProps { svgRef: React.RefObject<SVGSVGElement>; features: OverlayFeature[]; at: (e: number, n: number) => [number, number]; inside: (p: [number, number]) => boolean; disc: { pos: { x: number; y: number }; radius: number }; W: number; H: number; k: number; zoom: number; density: 'few' | 'more' }
/** The Moon's features: greedy by rank, each label beside its point, never over another label, pushed in from the limb, 12 screen pixels. */
function FeatureNames({ svgRef, features, at, inside, disc, W, H, k, zoom, density }: FeatureProps) {
  const phone = typeof window !== 'undefined' && window.matchMedia('(max-width: 699px)').matches
  const cap = nameBudget(phone, zoom)
  const boxes: [number, number, number, number][] = [] // x0, y0, x1, y1 in frame pixels
  const hit = (b: [number, number, number, number]) => boxes.some((c) => b[0] < c[2] && b[2] > c[0] && b[1] < c[3] && b[3] > c[1])
  const out: React.ReactNode[] = []
  const fs = 12 * k
  for (const f of features) {
    if (out.length >= cap) break
    if (!keepFeature(f, density, zoom)) continue
    const p = at(f.east_radii, f.north_radii)
    if (!inside(p)) continue
    // within 4 % of the limb a label is pushed inward
    const rho = Math.hypot(f.east_radii, f.north_radii)
    const a = rho > 0.96 ? at((f.east_radii * 0.96) / rho, (f.north_radii * 0.96) / rho) : p
    const w = f.name.length * 0.62 * fs + 6 * k, h = fs + 4 * k
    const left = a[0] > W * 0.7 || a[0] > disc.pos.x + disc.radius * 0.5 && a[0] + 9 * k + w > W
    let placed: { x: number; y: number; box: [number, number, number, number] } | null = null
    for (const dy of [0, 1, -1, 2]) {
      const y = a[1] + dy * (h + k)
      const x = a[0] + (left ? -9 * k : 9 * k)
      const box: [number, number, number, number] = left ? [x - w, y - h / 2 - 2 * k, x, y + h / 2 + 2 * k] : [x, y - h / 2 - 2 * k, x + w, y + h / 2 + 2 * k]
      if (box[0] < 0 || box[2] > W || box[1] < 0 || box[3] > H || hit(box)) continue
      placed = { x, y, box }
      break
    }
    if (!placed) continue
    boxes.push(placed.box)
    out.push(
      <g key={f.name} data-testid={`name-${f.name}`} data-state={f.state} data-x={p[0].toFixed(1)} data-y={p[1].toFixed(1)} opacity={f.state === 'terminator' ? 1 : 0.6}>
        <circle className="mk" cx={p[0]} cy={p[1]} r={3 * k} strokeWidth={k} />
        <path className="mk" d={`M${p[0]} ${p[1]}L${placed.x + (left ? 2 * k : -2 * k)} ${placed.y}`} strokeWidth={k} />
        <text x={placed.x} y={placed.y + 4 * k} fontSize={fs} strokeWidth={3 * k} textAnchor={left ? 'end' : 'start'}>{f.name}</text>
      </g>,
    )
  }
  return <svg ref={svgRef} viewBox={`0 0 ${W} ${H}`} preserveAspectRatio={t('liveview.xmidymid_meet')} className="names-overlay" data-testid="names-overlay" data-north-known="1" data-names-count={out.length} aria-hidden="true">{out}</svg>
}

const hhmm = (unix: number) => formatTime(new Date(unix * 1000))

/** The chips on the picture: only what needs saying (ADR 0022). When all is well there are none: the names are the state. */
export function NamesChips({ ans, pick, setPick, openNorth, noDisc = false }: { ans: OverlayAnswer | null; pick: string; setPick: (b: string) => void; openNorth: () => void; noDisc?: boolean }) {
  if (!ans) return null
  const chips = new Set(ans.chips.map((c) => c.key))
  const ev = ans.events?.[0]
  const lonely = noDisc && ans.body != null
  if (!chips.size && !ev && !lonely && !ans.mars) return null
  return (
    <div className="names-chips" data-testid="names-chips">
      {chips.has('pick_body') && (
        <label className="chip warn" data-testid="names-pick"><i />{t('overlay.chip_pick_body')}
          <select value={pick} onChange={(e) => setPick(e.target.value)} aria-label={t('overlay.chip_pick_body')}>
            <option value="">{t('overlay.choose')}</option>
            {PLANETS.map((b) => <option key={b} value={b}>{bodyName(b)}</option>)}
          </select>
        </label>
      )}
      {chips.has('north_assumed') && <button type="button" className="chip warn" data-testid="names-north" onClick={openNorth}><i />{t('overlay.chip_north_assumed')}</button>}
      {chips.has('north_needed') && <button type="button" className="chip warn" data-testid="names-north" onClick={openNorth}><i />{t('overlay.chip_north_needed')}</button>}
      {lonely && <span className="chip warn" data-testid="names-nodisc"><i />{t('overlay.chip_no_disc')}</span>}
      {chips.has('north_unchecked') && <button type="button" className="chip warn" data-testid="names-unchecked" onClick={openNorth}><i />{t('overlay.chip_north_unchecked')}</button>}
      {chips.has('north_disagrees') && <span className="chip warn" data-testid="names-disagrees"><i />{t('overlay.chip_north_disagrees')}</span>}
      {chips.has('no_names_yet') && <span className="chip off" data-testid="names-none"><i />{t('overlay.chip_no_names_yet', { body: bodyName(ans.chips.find((c) => c.key === 'no_names_yet')?.body ?? 'jupiter') })}</span>}
      {chips.has('out_of_range') && <span className="chip off" data-testid="names-range"><i />{t('overlay.chip_out_of_range', { body: bodyName('saturn') })}</span>}
      {ans.mars && <span className="chip info" data-testid="names-mars"><i />{t(ans.mars.tilt_deg >= 0 ? 'overlay.chip_mars_toward' : 'overlay.chip_mars_away', { cm: Math.round(ans.mars.cm_west_deg), tilt: Math.abs(Math.round(ans.mars.tilt_deg)), lit: Math.round(ans.mars.illuminated_pct) })}</span>}
      {ev && <span className="chip info" data-testid="names-event"><i />{t(ev.kind === 'shadow' ? 'overlay.event_shadow' : 'overlay.event_transit', { name: ev.moon, time: hhmm(ev.ends_unix) })}</span>}
    </div>
  )
}

/** "Which way is north?": the one-time answer (design 2.2, source 5), a compass the person turns until N points at a feature they know, and Mirrored. */
export function NamesCard({ status, names }: { status: Status | null; names: ReturnType<typeof useNames> }) {
  const [open, , closeIt] = useCard('names')
  const cur = names.answer ?? { north_deg: names.ans?.orientation.north_deg ?? 0, mirrored: names.ans?.orientation.mirrored ?? false }
  const [deg, setDeg] = useState(cur.north_deg)
  const [mir, setMir] = useState(cur.mirrored)
  const was = useRef(false)
  useEffect(() => { if (open && !was.current) { setDeg(cur.north_deg); setMir(cur.mirrored) } was.current = open }) // eslint-disable-line react-hooks/exhaustive-deps
  if (!open) return null
  const side = sideOf(status)
  return (
    <PictureCard id="names" title={t('overlay.card_title')} label={t('overlay.card_title')} testId="names-card" home="right" onClose={closeIt}>
      <div>
        <p className="hint-text">{t('overlay.card_help')}</p>
        <svg viewBox="-60 -60 120 120" className="names-compass" aria-hidden="true">
          <circle r="50" fill="none" style={{ stroke: 'var(--line)' }} strokeWidth="2" />
          <g transform={`rotate(${deg})`}>
            <path d="M0 -46L8 -26L0 -30L-8 -26Z" style={{ fill: 'var(--fg)' }} />
            <text y="-34" textAnchor="middle" fontSize="12" dy="-12" style={{ fill: 'var(--fg)' }}>N</text>
            <text x={mir ? 36 : -36} y="4" textAnchor="middle" fontSize="12" style={{ fill: 'var(--muted)' }}>{t('overlay.compass_east')}</text>
          </g>
        </svg>
        <RangeField label={t('overlay.card_north')} value={deg} min={0} max={359} step={1} show={t('overlay.card_degrees', { deg: Math.round(deg) })} onChange={setDeg} />
        <Switch label={t('overlay.mirrored')} checked={mir} onChange={setMir} hint={t('overlay.card_mirrored_hint')} />
        <p className="hint-text">{t('overlay.card_kept', { side: side === 'any' ? t('overlay.side_any') : side === 'west' ? t('overlay.side_west') : t('overlay.side_east') })}</p>
        <button type="button" className="wide" data-testid="names-save" onClick={() => { names.setAnswer({ north_deg: deg, mirrored: mir }); closeIt() }}>{t('overlay.card_use')}</button>
        {names.answer && <button type="button" className="wide" data-testid="names-forget" onClick={() => { names.setAnswer(null); closeIt() }}>{t('overlay.card_forget')}</button>}
      </div>
    </PictureCard>
  )
}
