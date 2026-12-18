import { useEffect, useState } from 'react'
import { Status } from '../api'
import { t } from '../i18n'
import { Framing, framingOf, SkyObject } from './skyApi'
import './framing.css'

/**
 * The Framing block of the object card (milestone I9, the part that needs no map): the field of view the active optics give, how big the object is in it
 * and a small schematic of the frame with the object drawn at its size and angle. The numbers come from the server (`/api/sky/framing`, ADR 0071); this file
 * only draws them. Without optics the block stays, greyed, and says what is missing (ADR 0021: greyed with its reason, never hidden).
 *
 * The drawing is the sky as the eye sees it (north up when the camera angle is 0, east on the left). A normal picture at angle A: its north arrow points A
 * degrees clockwise from the picture's top, its east arrow 90 degrees counter-clockwise of north; an object whose axis is at position angle P lies
 * (P - A) degrees counter-clockwise from the top. A mirrored picture swaps the two senses (ADR 0071, section 4).
 */

const W = 220, H = 150, PAD = 10
const MISSING = ['camera', 'focal_length', 'pixel_size'] as const
const missingKey = (m: string[]) => `sky.framing.missing_${MISSING.find((k) => m.includes(k)) ?? 'camera'}`
const f1 = (v: number, d = 1) => v.toFixed(d)

function useFraming(o: SkyObject, status: Status | null) {
  const [f, setF] = useState<{ s: 'loading' } | { s: 'ok'; f: Framing } | { s: 'failed' }>({ s: 'loading' })
  const cam = status?.camera
  // what the server reads from the status, so a changed focal length, a binning or a turned rotator draws again
  const dep = [o.id, status?.optics?.effective_focal_mm, status?.optics?.pixel_size_um, cam?.width, cam?.height, cam?.binning, status?.rotator?.sky_pa_deg, status?.solve?.rotation_deg].join('|')
  useEffect(() => {
    const ctl = new AbortController()
    ;(async () => {
      const r = await framingOf(o, ctl.signal)
      if (ctl.signal.aborted) return
      setF(r.ok ? { s: 'ok', f: r.value } : { s: 'failed' })
    })()
    return () => ctl.abort()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [dep])
  return f
}

function Schematic({ f, o }: { f: Framing; o: SkyObject }) {
  const fld = f.field!
  const mirrored = f.parity === 'mirrored'
  const sign = mirrored ? 1 : -1 // the sense of a position angle on the screen: counter-clockwise (negative in SVG) on a normal picture
  const k = Math.min((W - 2 * PAD) / fld.width_deg, (H - 2 * PAD) / fld.height_deg)
  const fw = fld.width_deg * k, fh = fld.height_deg * k
  const cx = W / 2, cy = H / 2
  const angle = f.angle.angle_deg ?? 0
  const major = o.size_arcmin ? (o.size_arcmin[0] / 60) * k : null
  const minor = o.size_arcmin ? ((o.size_arcmin[1] ?? o.size_arcmin[0]) / 60) * k : null
  const inFrame = f.object_angle_in_frame_deg ?? 0
  const nArrow = angle * (mirrored ? -1 : 1) // north is A degrees clockwise from the picture's top (normal)
  const eArrow = nArrow + 90 * (mirrored ? 1 : -1)
  const arrow = (deg: number, label: string) => {
    const r = (deg * Math.PI) / 180
    return (
      <g>
        <path d="M0 0 L0 -16 M-3 -12 L0 -16 L3 -12" className="fr-arrow" transform={`rotate(${deg})`} />
        <text x={23 * Math.sin(r)} y={-23 * Math.cos(r) + 3.5} textAnchor="middle" className="fr-letter">{label}</text>
      </g>
    )
  }
  return (
    <svg className="fr-svg" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={t('sky.framing.drawing')} data-testid="sky-framing-svg">
      <rect x={cx - fw / 2} y={cy - fh / 2} width={fw} height={fh} className="fr-frame" />
      <path d={`M${cx - 10} ${cy - fh / 2} h20`} className="fr-top" />
      {major != null && minor != null && (
        <ellipse cx={cx} cy={cy} rx={Math.max(1.5, minor / 2)} ry={Math.max(1.5, major / 2)} className="fr-object" transform={`rotate(${sign * inFrame} ${cx} ${cy})`} data-testid="sky-framing-object" />
      )}
      <path d={`M${cx - 4} ${cy} h8 M${cx} ${cy - 4} v8`} className="fr-centre" />
      <g transform={`translate(${PAD + 24} ${PAD + 26})`}>{arrow(nArrow, t('sky.framing.north'))}{arrow(eArrow, t('sky.framing.east'))}</g>
    </svg>
  )
}

export function FramingBlock({ o, status }: { o: SkyObject; status: Status | null }) {
  const st = useFraming(o, status)
  const body = (() => {
    if (st.s === 'loading') return <p className="hint-text" role="status">{t('sky.framing.loading')}</p>
    if (st.s === 'failed') return <p className="hint-text" role="status">{t('sky.framing.failed')}</p>
    const f = st.f
    if (!f.field) {
      return <p className="hint-text fr-reason" data-testid="sky-framing-reason">{t(missingKey(f.field_missing))}</p>
    }
    const fld = f.field
    return (
      <>
        <Schematic f={f} o={o} />
        <dl className="sky-facts" data-testid="sky-framing-facts">
          <dt>{t('sky.framing.field')}</dt><dd>{t('sky.framing.field_value', { w: f1(fld.width_deg, 2), h: f1(fld.height_deg, 2) })}</dd>
          <dt>{t('sky.framing.sampling')}</dt><dd>{t('sky.framing.sampling_value', { scale: f1(fld.scale_arcsec_px, 2) })}</dd>
          {f.percent_of_short_side != null && f.object_px != null && <><dt>{t('sky.framing.size')}</dt><dd>{t('sky.framing.size_value', { pct: f1(f.percent_of_short_side, f.percent_of_short_side < 10 ? 1 : 0), px: f.object_px })}</dd></>}
        </dl>
        {f.verdict ? <p className="fr-verdict" data-testid="sky-framing-verdict" data-verdict={f.verdict}>{t(`sky.framing.${f.verdict}`)}</p> : <p className="hint-text">{t('sky.framing.unknown_size')}</p>}
        <p className="hint-text">{f.angle.angle_deg != null ? t('sky.framing.angle', { angle: f1(f.angle.angle_deg, 1) }) : t('sky.framing.angle_none')}</p>
      </>
    )
  })()
  return (
    <section className="sky-framing" aria-label={t('sky.framing.title')} data-testid="sky-framing" aria-disabled={st.s === 'ok' && !st.f.field ? true : undefined}>
      <h4>{t('sky.framing.title')}</h4>
      {body}
    </section>
  )
}
