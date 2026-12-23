/**
 * The panels of a grid as the box lays them out (`GET /api/sky/framing` with `columns` and `rows`, ADR 0092), and the projection that puts them on a
 * picture centred on the object (gnomonic, north up, east left). The page does no panel geometry of its own.
 */
import { useEffect, useState } from 'react'
import type { MosaicChoice } from '../plan/api'

export interface SkyPoint { ra_hours: number; dec_deg: number }
export interface LaidPanel extends SkyPoint { col: number; row: number; seq: number; corners: SkyPoint[] }
export interface Layout { columns: number; rows: number; order: string; panels: LaidPanel[]; smallest_overlap_pct: number | null; covered: { width_deg: number; height_deg: number }; over_pole: boolean }
export interface Laid { layout: Layout; angle: number; width: number; height: number; scale: number; at: { east: number; north: number; angle: number | null } }

export interface Ask { ra_hours: number; dec_deg: number; angle: number | null; east: number; north: number; mosaic: MosaicChoice }

const query = (a: Ask) => {
  const q = new URLSearchParams({ ra_hours: String(a.ra_hours), dec_deg: String(a.dec_deg), columns: String(a.mosaic.columns), rows: String(a.mosaic.rows), overlap_pct: String(a.mosaic.overlap), order: a.mosaic.order })
  if (a.angle != null) q.set('angle', String(a.angle))
  if (a.east) q.set('offset_east_arcmin', String(a.east))
  if (a.north) q.set('offset_north_arcmin', String(a.north))
  return q.toString()
}

/** The layout for this choice; while a new one is on its way the last one stays (`at` says what it was laid for, so a drag can move it). */
export function useLayoutOf(ask: Ask | null, dep = ''): Laid | null {
  const [laid, setLaid] = useState<Laid | null>(null)
  const key = ask ? query(ask) : ''
  useEffect(() => {
    if (!ask) { setLaid(null); return }
    const ctl = new AbortController()
    const h = window.setTimeout(() => {
      void fetch(`/api/sky/framing?${key}`, { signal: ctl.signal }).then((r) => (r.ok ? r.json() : null)).then((j) => {
        if (!j?.mosaic || !j.field || ctl.signal.aborted) return
        setLaid({ layout: j.mosaic as Layout, angle: j.angle?.angle_deg ?? 0, width: j.field.width_deg, height: j.field.height_deg, scale: j.field.scale_arcsec_px, at: { east: ask.east, north: ask.north, angle: ask.angle } })
      }).catch(() => {})
    }, 60)
    return () => { window.clearTimeout(h); ctl.abort() }
    // `key` says everything `ask` does
  }, [key, dep]) // eslint-disable-line react-hooks/exhaustive-deps
  return ask ? laid : null
}

const RAD = Math.PI / 180
/** Degrees east and north of the centre on the tangent plane. */
export function project(centre: SkyPoint, p: SkyPoint): [number, number] {
  const d0 = centre.dec_deg * RAD, d = p.dec_deg * RAD, dr = (p.ra_hours - centre.ra_hours) * 15 * RAD
  const c = Math.sin(d0) * Math.sin(d) + Math.cos(d0) * Math.cos(d) * Math.cos(dr)
  return [(Math.cos(d) * Math.sin(dr)) / c / RAD, (Math.cos(d0) * Math.sin(d) - Math.sin(d0) * Math.cos(d) * Math.cos(dr)) / c / RAD]
}

/** A panel's centre as the framing offset of the object (arcminutes; the inverse of the box's `aim::Offset::apply`), for *Go there now* (ADR 0070). */
export function offsetTo(object: SkyPoint, p: SkyPoint): { offset_east_arcmin: number; offset_north_arcmin: number } {
  const dra = ((((p.ra_hours - object.ra_hours) % 24) + 36) % 24) - 12
  const r = (v: number) => Math.round(v * 1000) / 1000
  return { offset_east_arcmin: r(dra * 15 * Math.cos(object.dec_deg * RAD) * 60), offset_north_arcmin: r((p.dec_deg - object.dec_deg) * 60) }
}

/** The smallest number of turns between two camera angles; a frame turned half round covers the same sky. */
export const turnOf = (a: number, b: number) => Math.abs(((a - b + 90) % 180 + 180) % 180 - 90)
