import { ReactNode, useEffect, useId, useRef, useState } from 'react'
import { api, Status } from '../api'
import { noun, PROFILES, profileOf, ProfileId } from '../profile'
import { ErrorLine, ToneIcon, useAction } from './ui'
import { Modal } from './Modal'
import { t } from '../i18n'
import { guessType, isBuiltin, isGuiding } from '../drawing/builtins'
import { MakeDrawing } from '../drawing/MakeDrawing'
import { DrawingChoice, DrawingPreview, DrawingTiles, GuidingChoice, sizeError } from '../drawing/DrawingField'
import type { Spec } from '../drawing/schema'
import '../drawing/drawing.css'

/** A saved optical setup: the telescope with its reducer or Barlow, and the profile it is used for. */
export interface OpticalSetup {
  name: string
  profile: string | null
  focal_length_mm: number | null
  focal_multiplier: number
  pixel_size_um: number | null
  binning: number
  aperture_mm: number | null
  notes: string | null
  flat: string | null
  dark: string | null
  dark_exposure_us?: number | null
  dark_gain?: number | null
  /** how this train is guided: `guide_scope`, `oag` or `none` */
  guiding?: string | null
  drawing_type?: string | null
  drawing_size?: { length_mm: number | null; diameter_mm: number | null } | null
  /** the person's own drawing (ADR 0091), as the server cleaned it */
  drawing?: Spec | null
  /** where the main camera's centre is from the guide camera frame's centre, arcminutes (issue #1334), with the pier side it was measured on */
  guide_offset?: { east_arcmin: number; north_arcmin: number; side?: 'east' | 'west'; measured_unix?: number } | null
}
interface SetupList { active: string | null; modified: boolean; setups: OpticalSetup[] }
interface Snapshot { profile: string; focal_length_mm: number | null; effective_focal_mm: number | null; scale_arcsec_per_px: number | null; expected_radius_px: number | null; binning: number }
interface Applied { applied: string; before: Snapshot; after: Snapshot; not_restored: { what: string; name: string; reason: string }[] }

export const profileLabel = (id: string | null | undefined) => PROFILES.find((p) => p.id === id)?.label ?? id ?? ''

/** The name of the setup in use with its profile, as the camera tab and the profile picker show it: "Lunt + Barlow · Sun, H-alpha". */
export function setupLine(status: Status | null | undefined): string | null {
  const s = status?.optics?.setup
  if (!s?.active) return null
  return `${s.active}${s.modified ? ' (modified)' : ''} · ${profileLabel(profileOf(status))}`
}

const url = (name: string) => `/optics/setups/${encodeURIComponent(name)}`
/** Blank is none; anything that is not a number is NaN (and refused by the form). */
const num = (s: string): number | null => (s.trim() === '' ? null : Number(s))
const r0 = (n: number) => String(Math.round(n))
const r1 = (n: number) => String(Number(n.toFixed(1)))
const r2 = (n: number) => n.toFixed(2)
const isNum = (n: number | null): n is number => n != null && Number.isFinite(n)
const SCALE = 206.265 // arcseconds per pixel = 206.265 × pixel (µm) × binning / focal length (mm)

/** "800 mm (400 × 2) · f/16", the optics of a setup in one run. */
function opticsText(focal: number | null, mult: number, aperture: number | null): string {
  if (!isNum(focal)) return t('opticalsetups.no_focal_length')
  const eff = focal * mult
  return `${r0(eff)} mm${mult !== 1 ? ` (${r0(focal)} × ${mult})` : ''}${isNum(aperture) && aperture > 0 ? ` · f/${r1(eff / aperture)}` : ''}`
}

/** What is in use, read only: "800 mm (400 × 2) · f/16 · 1.60″/px · expected Sun radius 540 px · Sun, H-alpha". */
export function opticsSummary(status: Status | null, aperture: number | null): string {
  const o = status?.optics
  if (!o) return ''
  const p = profileOf(status)
  const parts = [opticsText(o.focal_length_mm, o.focal_multiplier, aperture)]
  if (o.scale_arcsec_per_px) parts.push(`${r2(o.scale_arcsec_per_px)}″/px`)
  if (o.expected_radius_px) parts.push(t('opticalsetups.expected_p_radius_expected_radius', { p: noun(p), expected_radius_px: r0(o.expected_radius_px) }))
  parts.push(profileLabel(p))
  return parts.join(' · ')
}

/** Does what is in use differ from this setup? The profile counts only when the setup has one (the server's rule). */
function differs(s: OpticalSetup, status: Status | null): boolean {
  const o = status?.optics
  if (!o) return true
  const same = (a: number | null, b: number | null) => (a == null || b == null ? a === b : Math.abs(a - b) < 1e-6)
  return !same(s.focal_length_mm, o.focal_length_mm) || !same(s.focal_multiplier, o.focal_multiplier) || !same(s.pixel_size_um, o.pixel_size_override_um) || s.binning !== o.binning || (!!s.profile && s.profile !== profileOf(status))
}

/** What differs from the saved setup, in words: ": profile Moon (saved: Planet), binning 2 (saved: 1)" */
function changes(s: OpticalSetup | undefined, status: Status | null): string {
  const o = status?.optics
  if (!s || !o) return ''
  const same = (a: number | null, b: number | null) => (a == null || b == null ? a === b : Math.abs(a - b) < 1e-6)
  const v = (x: number | null) => (x == null ? 'none' : String(x))
  const out: string[] = []
  if (!same(s.focal_length_mm, o.focal_length_mm)) out.push(t('opticalsetups.focal_length_focal_length_mm', { focal_length_mm: v(o.focal_length_mm), focal_length_mm2: v(s.focal_length_mm) }))
  if (!same(s.focal_multiplier, o.focal_multiplier)) out.push(t('opticalsetups.barlow_reducer_focal_multiplier_saved', { focal_multiplier: o.focal_multiplier, focal_multiplier2: s.focal_multiplier }))
  if (!same(s.pixel_size_um, o.pixel_size_override_um)) out.push(t('opticalsetups.pixel_size_pixel_size_override', { pixel_size_override_um: v(o.pixel_size_override_um), pixel_size_um: v(s.pixel_size_um) }))
  if (s.binning !== o.binning) out.push(t('opticalsetups.binning_binning_saved_binning2', { binning: o.binning, binning2: s.binning }))
  if (s.profile && s.profile !== profileOf(status)) out.push(t('opticalsetups.profile_status_saved_profile', { status: profileLabel(profileOf(status)), profile: profileLabel(s.profile as ProfileId) }))
  return out.length ? `: ${out.join(', ')}` : ''
}

const useList = (reloadOn: unknown[]) => {
  const [list, setList] = useState<OpticalSetup[]>([])
  const reload = async () => { const r = await api<SetupList>('GET', '/optics/setups'); setList(r.setups); return r.setups }
  useEffect(() => { reload().catch(() => {}) }, reloadOn) // eslint-disable-line react-hooks/exhaustive-deps
  return { list, reload }
}
const RECORDING_WHY = 'Off while a recording runs: the optical setup and the profile are written into the files being recorded.'

/** The page: one dropdown of the saved setups (choosing one applies it), one Manage button, one read-only line of what is in use. */
export function OpticalSetupPicker({ status, openManager, modalOpen }: { status: Status | null; openManager: () => void; modalOpen: boolean }) {
  const info = status?.optics?.setup
  const active = info?.active ?? null
  const modified = !!info?.modified
  const recording = !!status && status.capture.state !== 'idle'
  const { list, reload } = useList([active, modified, modalOpen])
  const [line, setLine] = useState<{ text: string; warn: string[] } | null>(null)
  const { err, busy, run } = useAction()
  const id = useId()
  useEffect(() => { if (modalOpen) setLine(null) }, [modalOpen])

  const match = active ? null : list.find((s) => !differs(s, status))?.name ?? null
  const value = active ?? match ?? ''
  const names = list.map((s) => s.name)
  if (active && !names.includes(active)) names.push(active)
  const apply = (name: string, verb: string) => run(async () => {
    const r = await api<Applied>('POST', `${url(name)}/apply`)
    const a = r.after
    setLine({
      text: `“${r.applied}” ${verb}: ${isNum(a.effective_focal_mm) ? t('opticalsetups.effective_focal_mm_mm', { effective_focal_mm: r0(a.effective_focal_mm) }) : t('opticalsetups.no_focal_length')} · ${a.scale_arcsec_per_px ? t('opticalsetups.scale_arcsec_per_px_px', { scale_arcsec_per_px: r2(a.scale_arcsec_per_px) }) : ''}${profileLabel(a.profile)}`,
      warn: r.not_restored.map((n) => t('opticalsetups.the_what_name_could_not', { what: n.what, name: n.name, reason: n.reason })),
    })
    await reload()
  })
  const aperture = list.find((s) => s.name === value)?.aperture_mm ?? null

  return (
    <div className="setups">
      <div className="field">
        <label htmlFor={id}>{t('opticalsetups.optical_setup')}</label>
        <select id={id} value={value} disabled={recording || busy} aria-describedby={recording ? `${id}-why` : undefined} onChange={(e) => { if (e.target.value) apply(e.target.value, 'applied') }}>
          {value === '' && <option value="">{t('opticalsetups.custom_not_saved')}</option>}
          {names.map((n) => <option key={n} value={n}>{n}{n === active && modified ? t('opticalsetups.modified') : ''}</option>)}
        </select>
        {recording && <p className="gate-why hint-text" id={`${id}-why`} role="note">{RECORDING_WHY}</p>}
      </div>
      {active && modified && (
        <p className="hint-text setup-modified">
          <ToneIcon tone="warn" size={12} />{' '}{t('opticalsetups.changed_since_active_was_saved', { active })}{changes(list.find((x) => x.name === active), status)}.{' '}
          <button type="button" className="quiet" disabled={busy || recording} aria-describedby={recording ? `${id}-why` : undefined} onClick={() => apply(active, 'restored')}>{t('opticalsetups.revert')}</button>
        </p>
      )}
      {line && (
        <div className="setup-result" role="status">
          <span>{line.text}</span>
          {line.warn.map((w) => <div key={w} className="warn">{w}</div>)}
        </div>
      )}
      <ErrorLine error={err} />
      <button type="button" className="wide" onClick={openManager}>{t('opticalsetups.manage')}</button>
      <p className="setup-summary" aria-label={t('opticalsetups.in_use')}>{opticsSummary(status, aperture)}</p>
    </div>
  )
}

/** A form row with its error under it, joined to the control for screen readers. */
function Row({ k, label, error, hint, children }: { k?: string; label: string; error?: string | null; hint?: ReactNode; children: (id: string, describedBy: string | undefined, invalid: boolean) => ReactNode }) {
  const uid = useId()
  const id = k ? `setup-f-${k}` : uid
  const eid = `${id}-e`
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      {children(id, error ? eid : undefined, !!error)}
      {error && <div className="field-err" id={eid}><ToneIcon tone="bad" size={12} /> {error}</div>}
      {hint && <div className="hint-text">{hint}</div>}
    </div>
  )
}

const baseName = (p: string | null | undefined) => (p ? p.split('/').pop() ?? p : null)
const BINNING = [1, 2, 3, 4]

/** The one form, for New and Edit. */
function SetupForm({ status, list, editing, onDone, onCancel, dirtyRef, held, withDrawing, making, onMake, onMade }: { /** the "Make a drawing of my telescope" view is in front of the form */ making: boolean; onMake: (open: boolean) => void; /** the box's list changed under the form: read it again */ onMade: () => Promise<unknown>; /** the deep-sky screen: the Drawing field and its preview */ withDrawing: boolean; /** set to whether the form holds typing that Save has not kept */ dirtyRef: { current: boolean }; /** Escape was pressed while it did */ held: boolean; status: Status | null; list: OpticalSetup[]; editing: OpticalSetup | null; onDone: (message: string) => void; onCancel: () => void }) {
  const o = status?.optics
  const active = o?.setup?.active ?? null
  const recording = !!status && status.capture.state !== 'idle'
  const isActive = !!editing && editing.name === active
  const activeSetup = list.find((s) => s.name === active)
  const [name, setName] = useState(editing?.name ?? '')
  const [focal, setFocal] = useState((editing ? editing.focal_length_mm : o?.focal_length_mm)?.toString() ?? '')
  const [mult, setMult] = useState(String(editing ? editing.focal_multiplier : o?.focal_multiplier ?? 1))
  const [pixel, setPixel] = useState((editing ? editing.pixel_size_um : o?.pixel_size_override_um)?.toString() ?? '')
  const [bin, setBin] = useState(editing ? editing.binning : o?.binning ?? 1)
  const [aperture, setAperture] = useState((editing ? editing.aperture_mm : activeSetup?.aperture_mm)?.toString() ?? '')
  const [profile, setProfile] = useState<string>(editing ? editing.profile ?? '' : profileOf(status))
  const [notes, setNotes] = useState(editing?.notes ?? '')
  const [goEast, setGoEast] = useState(editing?.guide_offset?.east_arcmin?.toString() ?? '')
  const [goNorth, setGoNorth] = useState(editing?.guide_offset?.north_arcmin?.toString() ?? '')
  // New: store the flat and dark in use (on). Edit: keep the stored ones, or replace them with those in use.
  const [useCurrent, setUseCurrent] = useState(!editing)
  const [tried, setTried] = useState(false)
  const own = editing?.drawing ?? null
  const [drawing, setDrawing] = useState<DrawingChoice>(() => ({
    type: own ? 'own' : isBuiltin(editing?.drawing_type) ? editing!.drawing_type as DrawingChoice['type'] : 'refractor',
    chosen: !!own || isBuiltin(editing?.drawing_type),
    length: editing?.drawing_size?.length_mm?.toString() ?? '', diameter: editing?.drawing_size?.diameter_mm?.toString() ?? '', mode: 'picture',
    guiding: isGuiding(editing?.guiding) ? editing!.guiding as DrawingChoice['guiding'] : isGuiding(own?.guiding?.kind) ? own!.guiding!.kind as DrawingChoice['guiding'] : 'guide_scope',
  }))
  const mark = JSON.stringify([name, focal, mult, pixel, bin, aperture, profile, notes, useCurrent, drawing.chosen && drawing.type !== 'own' && drawing.type, drawing.length, drawing.diameter, drawing.guiding, goEast, goNorth])
  const first = useRef(mark)
  dirtyRef.current = mark !== first.current
  useEffect(() => () => { dirtyRef.current = false }, [dirtyRef])
  const { err, busy, run } = useAction()
  const head = useRef<HTMLHeadingElement>(null)
  useEffect(() => { head.current?.focus() }, [])

  const curFlat = status?.flats?.name ?? null
  const curDark = status?.darks?.name ?? null
  const flat = editing && !useCurrent ? editing.flat : curFlat
  const dark = editing && !useCurrent ? editing.dark : curDark
  const nm = name.trim()
  const f = num(focal), m = num(mult), px = num(pixel), ap = num(aperture)
  const errors: Record<string, string | null> = {
    name: nm === '' ? t('opticalsetups.give_the_setup_a_name') : [...nm].length > 40 ? t('opticalsetups.the_name_is_at_most') : nm.includes('/') ? t('opticalsetups.the_name_cannot_contain_a') : /[\u0000-\u001f\u007f]/.test(nm) ? t('opticalsetups.the_name_cannot_contain_control') : list.some((s) => s.name === nm && s.name !== editing?.name) ? t('opticalsetups.there_is_already_an_optical', { nm }) : null,
    focal: f != null && (!Number.isFinite(f) || f < 10 || f > 20000) ? t('opticalsetups.the_focal_length_is_10') : null,
    mult: m == null || !Number.isFinite(m) || m < 0.2 || m > 10 ? t('opticalsetups.the_factor_is_0_2') : null,
    pixel: px != null && (!Number.isFinite(px) || px < 0.5 || px > 50) ? t('opticalsetups.the_pixel_size_is_0') : null,
    aperture: ap != null && (!Number.isFinite(ap) || ap < 5 || ap > 5000) ? t('opticalsetups.the_aperture_is_5_to') : null,
    notes: notes.trim().length > 500 ? t('opticalsetups.notes_are_at_most_500') : null,
    guide_offset: (() => {
      const e = num(goEast), n = num(goNorth)
      if (e == null && n == null) return null
      return e == null || n == null || !Number.isFinite(e) || !Number.isFinite(n) || Math.abs(e) > 300 || Math.abs(n) > 300 ? t('opticalsetups.guide_offset_range') : null
    })(),
    tube_length: withDrawing && sizeError(drawing.length, 60, 3000) ? t('drawingform.size_range', { min: 60, max: 3000 }) : null,
    tube_diameter: withDrawing && sizeError(drawing.diameter, 10, 600) ? t('drawingform.size_range', { min: 10, max: 600 }) : null,
  }
  // an error shows when it is certain (the field has something in it) or once Save was pressed
  const touched: Record<string, boolean> = { name: nm !== '', focal: focal.trim() !== '', mult: true, pixel: pixel.trim() !== '', aperture: aperture.trim() !== '', notes: true, guide_offset: goEast.trim() !== '' || goNorth.trim() !== '' }
  const shown = (k: string) => (tried || touched[k] ? errors[k] : null)
  const firstBad = Object.keys(errors).find((k) => errors[k])

  const effective = isNum(f) && isNum(m) ? f * m : null
  const camPx = o?.pixel_size_source === 'camera' ? o.pixel_size_um : null
  const pxUse = isNum(px) ? px : camPx
  const scale = effective && isNum(pxUse) ? (SCALE * pxUse * bin) / effective : null
  // the radius belongs to the profile: only what is known (the profile in use, or the same kind of target) is computed
  const cur = profileOf(status)
  const sameTarget = profile === '' || profile === cur || (profile.startsWith('sun') && cur.startsWith('sun'))
  const radiusArcsec = o ? o.target_radius_arcsec ?? o.solar_radius_arcsec : null
  const radius = scale && sameTarget && radiusArcsec ? radiusArcsec / scale : null
  const fratio = effective && isNum(ap) && ap > 0 ? effective / ap : null

  // the drawing: the built-in one is guessed from the name and the focal ratio until a tile is tapped
  const apx = isNum(ap) && ap > 0 ? ap : null, fx = isNum(f) && f > 0 ? f : null
  const guess = guessType(nm, apx, fx)
  const choice: DrawingChoice = drawing.chosen ? drawing : { ...drawing, type: guess }
  const cam = status?.camera
  const devices = cam ? { rotator: !!status?.rotator, filterWheel: !!status?.filter_wheel, focuser: !!status?.focuser } : undefined
  const sensor = cam ? [status?.roi?.sensor_width ?? cam.width, status?.roi?.sensor_height ?? cam.height] : null
  const facts = [
    fratio ? `f/${r1(fratio)}` : null, scale ? `${r2(scale)}″/px` : null,
    scale && sensor ? t('drawingform.field', { width: r1((sensor[0] / bin) * scale / 3600), height: r1((sensor[1] / bin) * scale / 3600) }) : null,
  ].filter(Boolean).join(' · ')

  const submit = (use: boolean) => {
    setTried(true)
    if (firstBad) { document.getElementById(`setup-f-${firstBad}`)?.focus(); return }
    const body: Record<string, unknown> = {
      profile: profile || null, focal_length_mm: f, focal_multiplier: m, pixel_size_um: px, binning: bin, aperture_mm: ap, notes: notes.trim() || null,
    }
    if (withDrawing) {
      body.guiding = drawing.guiding
      body.drawing_type = drawing.chosen && drawing.type !== 'own' ? drawing.type : drawing.type === 'own' ? editing?.drawing_type ?? null : null
      body.drawing_size = drawing.length.trim() || drawing.diameter.trim() ? { length_mm: num(drawing.length), diameter_mm: num(drawing.diameter) } : null
    }
    if (editing) {
      if (nm !== editing.name) body.rename_to = nm
      if (!useCurrent) Object.assign(body, { flat: editing.flat, dark: editing.dark, dark_exposure_us: editing.dark_exposure_us ?? null, dark_gain: editing.dark_gain ?? null })
      if (!isActive) body.activate = false
    } else if (!useCurrent) {
      Object.assign(body, { flat: null, dark: null, dark_exposure_us: null, dark_gain: null })
    }
    // the flat and dark in use are stored when the keys are left out: the server fills them from what is in use
    run(async () => {
      await api('PUT', url(editing ? editing.name : nm), body)
      // a built-in tile chosen over a drawing of one's own: that one goes (Save is the confirmation; the tile says so)
      if (own && choice.type !== 'own') await api('DELETE', `${url(nm)}/drawing`)
      // the offset of the guide camera from the main camera has a route of its own (it is measured, not part of the optics)
      const ge = num(goEast), gn = num(goNorth), had = editing?.guide_offset
      if (ge != null && gn != null && (ge !== had?.east_arcmin || gn !== had?.north_arcmin)) await api('PUT', `${url(nm)}/guide-offset`, { east_arcmin: ge, north_arcmin: gn, ...(had?.side ? { side: had.side } : {}) })
      else if (ge == null && gn == null && had) await api('DELETE', `${url(nm)}/guide-offset`)
      const applies = use || isActive
      if (applies && !recording) await api('POST', `${url(nm)}/apply`)
      onDone(applies && recording ? t('opticalsetups.saved_nm_not_applied_a', { nm }) : applies ? t('opticalsetups.saved_nm_and_in_use', { nm }) : t('opticalsetups.saved_nm', { nm }))
    })
  }
  const bins = BINNING.includes(bin) ? BINNING : [...BINNING, bin].sort((a, b) => a - b)
  const apertureRow = (
    <Row k="aperture" label={t('opticalsetups.aperture_mm')} error={shown('aperture')} hint={fratio ? <span className="fratio">f/{r1(fratio)}</span> : t('opticalsetups.optional_for_the_f_ratio')}>{(id, d, bad) => <input id={id} aria-describedby={d} aria-invalid={bad} inputMode="decimal" value={aperture} onChange={(e) => setAperture(e.target.value)} placeholder="mm" />}</Row>
  )

  // the assistant's view stays mounted once opened, so its typing survives going back to the form
  const [opened, setOpened] = useState(false)
  useEffect(() => { if (making) setOpened(true) }, [making])

  return (
    <>
    {editing && (making || opened) && (
      <div className={making ? 'dwg-make-host' : 'dwg-off'}>
        <MakeDrawing name={editing.name} hasOwn={!!own} guiding={drawing.guiding} devices={devices} onCancel={() => onMake(false)}
          onSaved={async () => { await onMade(); setDrawing((d) => ({ ...d, type: 'own', chosen: true })); onMake(false) }}
          onReset={async () => { await onMade(); setDrawing((d) => ({ ...d, type: isBuiltin(editing.drawing_type) ? editing.drawing_type as DrawingChoice['type'] : guess, chosen: isBuiltin(editing.drawing_type) })); onMake(false) }} />
      </div>
    )}
    <form className={making ? 'modal-view dwg-off' : 'modal-view'} noValidate onSubmit={(e) => { e.preventDefault(); submit(false) }}>
      <div className="modal-body">
        <div className={withDrawing ? 'setup-cols' : undefined}>
        <div>
        <button type="button" className="quiet back" onClick={onCancel}>{t('opticalsetups.back_to_the_list')}</button>
        <h3 className="modal-sub" tabIndex={-1} ref={head}>{editing ? t('opticalsetups.edit_name', { name: editing.name }) : t('opticalsetups.new_optical_setup')}</h3>
        {!editing && <p className="hint-text">{t('opticalsetups.starts_from_the_optics_in')}</p>}
        <Row k="name" label={t('opticalsetups.name')} error={shown('name')}>{(id, d, bad) => <input id={id} aria-describedby={d} aria-invalid={bad} autoComplete="off" value={name} onChange={(e) => setName(e.target.value)} placeholder={t('opticalsetups.e_g_lunt_barlow')} />}</Row>
        <div className="grid2">
          <Row k="focal" label={t('opticalsetups.focal_length_mm')} error={shown('focal')}>{(id, d, bad) => <input id={id} aria-describedby={d} aria-invalid={bad} inputMode="decimal" value={focal} onChange={(e) => setFocal(e.target.value)} placeholder="telescope" />}</Row>
          <Row k="mult" label={t('opticalsetups.barlow_or_reducer')} error={shown('mult')}>
            {(id, d, bad) => (
              <>
                <input id={id} aria-describedby={d} aria-invalid={bad} inputMode="decimal" list="barlow-presets" value={mult} onChange={(e) => setMult(e.target.value)} />
                <datalist id="barlow-presets">{[0.5, 0.63, 0.8, 1, 1.25, 1.5, 2, 2.5, 3, 4, 5].map((x) => <option key={x} value={x} />)}</datalist>
              </>
            )}
          </Row>
          <Row k="pixel" label={t('opticalsetups.pixel_size_override_m')} error={shown('pixel')} hint={isNum(camPx) && !isNum(px) ? t('opticalsetups.blank_the_camera_s_campx', { camPx }) : 'optional'}>{(id, d, bad) => <input id={id} aria-describedby={d} aria-invalid={bad} inputMode="decimal" value={pixel} onChange={(e) => setPixel(e.target.value)} placeholder="µm" />}</Row>
          <Row label={t('opticalsetups.binning')}>{(id) => <select id={id} value={bin} onChange={(e) => setBin(parseInt(e.target.value))}>{bins.map((b) => <option key={b} value={b}>{b}</option>)}</select>}</Row>
          {withDrawing && apertureRow}
        </div>
        {!withDrawing && apertureRow}
        {withDrawing && <GuidingChoice value={choice} onChange={setDrawing} />}
        {withDrawing && <DrawingTiles value={choice} onChange={setDrawing} own={own} guess={guess} aperture={apx} focal={fx} onMake={editing ? () => onMake(true) : null} />}
        <Row label={t('opticalsetups.profile_for_this_setup')} hint={t('opticalsetups.using_the_setup_switches_to')}>
          {(id) => (
            <select id={id} value={profile} onChange={(e) => setProfile(e.target.value)}>
              <option value="">{t('opticalsetups.keep_the_current_profile')}</option>
              {PROFILES.map((p) => <option key={p.id} value={p.id}>{p.label}</option>)}
            </select>
          )}
        </Row>
        {(!withDrawing || drawing.guiding !== 'oag') && (
          <Row k="guide_offset" label={t('opticalsetups.guide_offset')} error={shown('guide_offset')} hint={t('opticalsetups.guide_offset_hint')}>
            {(id, d, bad) => (
              <div className="grid2">
                <input id={id} data-testid="guide-offset-east" aria-describedby={d} aria-invalid={bad} aria-label={t('opticalsetups.guide_offset_east')} inputMode="decimal" value={goEast} onChange={(e) => setGoEast(e.target.value)} placeholder={t('opticalsetups.guide_offset_east')} />
                <input data-testid="guide-offset-north" aria-describedby={d} aria-invalid={bad} aria-label={t('opticalsetups.guide_offset_north')} inputMode="decimal" value={goNorth} onChange={(e) => setGoNorth(e.target.value)} placeholder={t('opticalsetups.guide_offset_north')} />
              </div>
            )}
          </Row>
        )}
        <Row k="notes" label={t('opticalsetups.notes')} error={shown('notes')}>{(id, d, bad) => <input id={id} aria-describedby={d} aria-invalid={bad} value={notes} onChange={(e) => setNotes(e.target.value)} placeholder="optional" />}</Row>
        <p className="setup-calc" aria-live="polite">
          {effective ? t('opticalsetups.effective_mm_effective', { effective: r0(effective) }) : t('opticalsetups.no_focal_length_yet')}{scale ? t('opticalsetups.scale_px', { scale: r2(scale) }) : t('opticalsetups.scale_not_known_needs_a')}{radius ? t('opticalsetups.expected_profile_radius_radius_px', { profile: noun(profile ? (profile as ProfileId) : cur), radius: r0(radius) }) : ''}
        </p>
        <div className="setup-stored">
          <p>{t('opticalsetups.flat')}{' '}<b>{baseName(flat) ?? 'none'}</b></p>
          <p>{t('opticalsetups.dark')}{' '}<b>{baseName(dark) ?? 'none'}</b></p>
          <label className="check">
            <input type="checkbox" checked={useCurrent} onChange={(e) => setUseCurrent(e.target.checked)} />
            <span>{editing ? t('opticalsetups.replace_the_stored_flat_and') : t('opticalsetups.include_the_current_flat_and')}</span>
          </label>
          {editing && !useCurrent && <p className="hint-text">{t('opticalsetups.the_stored_ones_are_kept')}{' '}{baseName(curFlat) ?? t('opticalsetups.no_flat')}{' '}{t('opticalsetups.and')}{' '}{baseName(curDark) ?? t('opticalsetups.no_dark')}.</p>}
        </div>
        </div>
        {withDrawing && <DrawingPreview value={choice} onChange={setDrawing} own={own} guess={guess} aperture={apx} focal={fx} devices={devices} effective={effective} facts={facts} />}
        </div>
      </div>
      <div className="modal-foot">
        <ErrorLine error={err} />
        {held && <p className="hint-text" role="status">{t('opticalsetups.escape_keeps_this_form_open')}</p>}
        {tried && firstBad && <div className="err" role="alert">{t('opticalsetups.fix_the_marked_fields_before')}</div>}
        <div className="btnrow tight wrap">
          <button type="button" className="grow" onClick={onCancel}>{t('opticalsetups.cancel')}</button>
          {!editing && <button type="button" className="grow" disabled={busy || recording} aria-describedby={recording ? 'setup-use-why' : undefined} onClick={() => submit(true)}>{t('opticalsetups.save_and_use')}</button>}
          <button type="submit" className="primary grow" disabled={busy}>{t('opticalsetups.save')}</button>
        </div>
        {recording && !editing && <p className="gate-why hint-text" id="setup-use-why" role="note">{t('opticalsetups.save_and_use_is_off')}</p>}
        {recording && isActive && <p className="hint-text">{t('opticalsetups.a_recording_runs_save_keeps')}</p>}
      </div>
    </form>
    </>
  )
}

/** Manage: the list of saved setups with Edit, Duplicate and Delete, and the one form for New and Edit. */
export function OpticalSetupsModal({ status, onClose, drawing = false }: { status: Status | null; onClose: () => void; /** deep sky: the form draws the telescope */ drawing?: boolean }) {
  const info = status?.optics?.setup
  const active = info?.active ?? null
  const modified = !!info?.modified
  const [view, setView] = useState<{ form: true; editing: string | null } | null>(null)
  const { list, reload } = useList([active, modified])
  const [note, setNote] = useState<string | null>(null)
  const [ask, setAsk] = useState<string | null>(null)
  const [focusId, setFocusId] = useState<string | null>(null)
  const dirty = useRef(false)
  const [held, setHeld] = useState(false)
  const [making, setMaking] = useState(false)
  useEffect(() => { setHeld(false); setMaking(false) }, [view])
  const { err, busy, run } = useAction()
  useEffect(() => { if (focusId) { document.getElementById(focusId)?.focus(); setFocusId(null) } }, [focusId, view, ask])

  const duplicate = (s: OpticalSetup) => run(async () => {
    let n = `${s.name} copy`.slice(0, 40)
    for (let i = 2; list.some((x) => x.name === n); i++) n = t('opticalsetups.name_copy_number', { name: s.name.slice(0, 34), number: i })
    await api('PUT', url(n), { ...s, name: n, activate: false })
    if (s.drawing) await api('PUT', `${url(n)}/drawing`, s.drawing)
    await reload()
    setNote(t('opticalsetups.duplicated_as_number', { number: n }))
    setFocusId(`setup-edit-${n}`)
  })
  const remove = (n: string) => run(async () => {
    await api('DELETE', url(n))
    setAsk(null); setNote(t('opticalsetups.deleted_number', { number: n }))
    await reload()
    setFocusId('setup-new')
  })
  const editing = view?.editing ? list.find((s) => s.name === view.editing) ?? null : null

  return (
    <Modal title={making && editing ? t('drawingai.title', { name: editing.name }) : t('opticalsetups.optical_setups')} className={drawing && view ? 'optics-drawing' : ''}
      onClose={making ? () => setMaking(false) : onClose} canEscape={() => { if (!making && dirty.current) { setHeld(true); return false } return true }}>
      {view && (view.editing == null || editing) ? (
        <SetupForm
          key={view.editing ?? '*new'} withDrawing={drawing} dirtyRef={dirty} held={held} status={status} list={list} editing={editing}
          making={making} onMake={setMaking} onMade={reload}
          onCancel={() => { setView(null); setFocusId(view.editing ? `setup-edit-${view.editing}` : 'setup-new') }}
          onDone={async (m) => { await reload(); setView(null); setNote(m); setFocusId('setup-new') }}
        />
      ) : (
        <div className="modal-view">
          <div className="modal-body">
            {note && <p className="setup-note" role="status">{note}</p>}
            <ErrorLine error={err} />
            {list.length === 0 && <p className="hint-text">{t('opticalsetups.no_saved_optical_setups_yet')}</p>}
            <ul className="setup-list">
              {list.map((s) => {
                const aperture = s.aperture_mm
                return (
                  <li key={s.name} className="setup-row">
                    <div className="setup-row-head">
                      <b className="setup-name">{s.name}</b>
                      {s.name === active && <span className="tag ok"><ToneIcon tone="ok" size={12} />{' '}{t('opticalsetups.in_use')}{modified ? t('opticalsetups.modified_2') : ''}</span>}
                    </div>
                    <div className="hint-text">{opticsText(s.focal_length_mm, s.focal_multiplier, aperture)} · {profileLabel(s.profile) || t('opticalsetups.keeps_the_current_profile')}</div>
                    {ask === s.name ? (
                      <div className="confirm" role="group" aria-label={t('opticalsetups.delete_name', { name: s.name })}>
                        <p>{t('opticalsetups.delete_name_its_values_profile', { name: s.name })}</p>
                        <div className="btnrow tight">
                          <button type="button" className="grow" id={`setup-cancel-${s.name}`} autoFocus onClick={() => { setAsk(null); setFocusId(`setup-del-${s.name}`) }}>{t('opticalsetups.cancel')}</button>
                          <button type="button" className="danger grow" disabled={busy} onClick={() => remove(s.name)}>{t('opticalsetups.delete')}</button>
                        </div>
                      </div>
                    ) : (
                      <div className="btnrow tight wrap">
                        <button type="button" className="small" id={`setup-edit-${s.name}`} aria-label={t('opticalsetups.edit_name', { name: s.name })} onClick={() => { setNote(null); setView({ form: true, editing: s.name }) }}>{t('opticalsetups.edit')}</button>
                        <button type="button" className="small" aria-label={t('opticalsetups.duplicate_name', { name: s.name })} disabled={busy} onClick={() => duplicate(s)}>{t('opticalsetups.duplicate')}</button>
                        <button type="button" className="small danger-outline" id={`setup-del-${s.name}`} aria-label={t('opticalsetups.delete_name_2', { name: s.name })} onClick={() => setAsk(s.name)}>{t('opticalsetups.delete')}</button>
                      </div>
                    )}
                  </li>
                )
              })}
            </ul>
          </div>
          <div className="modal-foot">
            <button type="button" className="primary wide" id="setup-new" onClick={() => { setNote(null); setAsk(null); setView({ form: true, editing: null }) }}>{t('opticalsetups.new_setup')}</button>
          </div>
        </div>
      )}
    </Modal>
  )
}
