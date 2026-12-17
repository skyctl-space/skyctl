import { useId, useState } from 'react'
import { t } from '../i18n'
import { addObject, UserObject } from './listsApi'
import { formatDec, formatRa, problemText } from './listsText'

/**
 * An object of your own by name and J2000 position (milestone I7). Hours or degrees for the right ascension is asked with a switch and every box says its
 * unit; the server checks again (the numbers here only save a round trip). Nothing is sent to the mount from here: a Go to is the object card's.
 */
type Mode = 'hours' | 'degrees'
const num = (s: string): number | null => (s.trim() === '' ? 0 : /^\d+(\.\d+)?$/.test(s.trim()) ? Number(s) : NaN)

export interface Parsed { ra?: number; dec?: number; errors: Record<string, string> }
export function parsePosition(f: { mode: Mode; h: string; m: string; s: string; deg: string; sign: 1 | -1; dd: string; dm: string; ds: string }): Parsed {
  const errors: Record<string, string> = {}
  let ra: number | undefined, dec: number | undefined
  if (f.mode === 'hours') {
    const h = f.h.trim() === '' ? NaN : num(f.h), m = num(f.m), s = num(f.s)
    if (Number.isNaN(h) || h == null || !Number.isInteger(h) || h < 0 || h > 23) errors.h = t('sky.obj.err_hours')
    if (Number.isNaN(m) || m == null || !Number.isInteger(m) || m > 59) errors.m = t('sky.obj.err_minutes')
    if (Number.isNaN(s) || s == null || s >= 60) errors.s = t('sky.obj.err_seconds')
    if (!errors.h && !errors.m && !errors.s) ra = ((h as number) + (m as number) / 60 + (s as number) / 3600) * 15
  } else {
    const d = f.deg.trim() === '' ? NaN : num(f.deg)
    if (Number.isNaN(d) || d == null || d >= 360) errors.deg = t('sky.obj.err_ra_degrees')
    else ra = d
  }
  const d = f.dd.trim() === '' ? NaN : num(f.dd), m = num(f.dm), s = num(f.ds)
  if (Number.isNaN(d) || d == null || !Number.isInteger(d) || d > 90) errors.dd = t('sky.obj.err_dec_degrees')
  if (Number.isNaN(m) || m == null || !Number.isInteger(m) || m > 59) errors.dm = t('sky.obj.err_minutes')
  if (Number.isNaN(s) || s == null || s >= 60) errors.ds = t('sky.obj.err_seconds')
  if (!errors.dd && !errors.dm && !errors.ds) {
    const v = (d as number) + (m as number) / 60 + (s as number) / 3600
    if (v > 90) errors.dd = t('sky.obj.err_dec_range')
    else dec = f.sign * v
  }
  return { ra, dec, errors }
}

function Box({ id, value, unit, label, error, onChange, onBlur, wide }: { id: string; value: string; unit: string; label: string; error?: string; onChange: (v: string) => void; onBlur: () => void; wide?: boolean }) {
  return (
    <div className={`sky-nbox${wide ? ' wide' : ''}`}>
      <input id={id} inputMode="decimal" autoComplete="off" value={value} aria-label={label} aria-invalid={error ? true : undefined} aria-describedby={error ? `${id}-e` : undefined} onChange={(e) => onChange(e.target.value)} onBlur={onBlur} />
      <span aria-hidden="true">{unit}</span>
    </div>
  )
}

export function ObjectForm({ onCancel, onSaved }: { onCancel: () => void; onSaved: (o: UserObject) => void }) {
  const uid = useId()
  const [name, setName] = useState('')
  const [mode, setMode] = useState<Mode>('hours')
  const [f, setF] = useState({ h: '', m: '', s: '', deg: '', dd: '', dm: '', ds: '' })
  const [sign, setSign] = useState<1 | -1>(1)
  const [note, setNote] = useState('')
  const [touched, setTouched] = useState<Record<string, boolean>>({})
  const [tried, setTried] = useState(false)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const p = parsePosition({ mode, ...f, sign })
  const nameBad = name.trim() === ''
  const bad = nameBad || !!Object.keys(p.errors).length
  const show = (k: string) => (tried || touched[k] ? p.errors[k] : undefined)
  const touch = (k: string) => () => setTouched((x) => ({ ...x, [k]: true }))
  const set = (k: keyof typeof f) => (v: string) => setF((x) => ({ ...x, [k]: v }))

  const save = async () => {
    setTried(true)
    if (bad || busy || p.ra == null || p.dec == null) return
    setBusy(true); setErr(null)
    const r = await addObject({ name: name.trim(), ra_deg: p.ra, dec_deg: p.dec, epoch: 'j2000', origin: 'typed', ...(note.trim() ? { note: note.trim() } : {}) } as never)
    setBusy(false)
    if (r.ok) onSaved(r.value.object)
    else setErr(problemText(r.problem))
  }
  const eh = (k: string) => { const e = show(k); return e ? <p className="err sky-ferr" id={`${uid}-${k}-e`} role="alert">{e}</p> : null }

  return (
    <form className="sky-form" data-testid="sky-objform" onSubmit={(e) => { e.preventDefault(); void save() }} noValidate>
      <h3 className="sky-h">{t('sky.obj.title')}</h3>
      <div className="field">
        <label htmlFor={`${uid}-name`}>{t('sky.obj.name')}</label>
        <input id={`${uid}-name`} data-testid="sky-obj-name" value={name} maxLength={120} autoComplete="off" onChange={(e) => setName(e.target.value)} onBlur={touch('name')} aria-invalid={(tried || touched.name) && nameBad ? true : undefined} placeholder={t('sky.obj.name_placeholder')} />
        {(tried || touched.name) && nameBad && <p className="err sky-ferr" role="alert">{t('sky.obj.err_name')}</p>}
      </div>
      <div className="field" role="group" aria-labelledby={`${uid}-ra`}>
        <span className="sky-lab" id={`${uid}-ra`}>{t('sky.obj.ra')}</span>
        <div className="sky-nboxes">
          {mode === 'hours' ? (
            <>
              <Box id={`${uid}-h`} value={f.h} unit={t('sky.obj.unit_h')} label={t('sky.obj.ra_hours')} error={show('h')} onChange={set('h')} onBlur={touch('h')} />
              <Box id={`${uid}-m`} value={f.m} unit={t('sky.obj.unit_min')} label={t('sky.obj.ra_minutes')} error={show('m')} onChange={set('m')} onBlur={touch('m')} />
              <Box id={`${uid}-s`} value={f.s} unit={t('sky.obj.unit_sec')} label={t('sky.obj.ra_seconds')} error={show('s')} onChange={set('s')} onBlur={touch('s')} />
            </>
          ) : <Box id={`${uid}-deg`} wide value={f.deg} unit={t('sky.obj.unit_deg')} label={t('sky.obj.ra_degrees')} error={show('deg')} onChange={set('deg')} onBlur={touch('deg')} />}
        </div>
        {eh('h')}{eh('m')}{eh('s')}{eh('deg')}
        <div className="seg sky-seg" role="radiogroup" aria-label={t('sky.obj.ra_unit')}>
          <button type="button" role="radio" aria-checked={mode === 'hours'} className={mode === 'hours' ? 'on' : ''} onClick={() => setMode('hours')} data-testid="sky-obj-hours">{t('sky.obj.mode_hours')}</button>
          <button type="button" role="radio" aria-checked={mode === 'degrees'} className={mode === 'degrees' ? 'on' : ''} onClick={() => setMode('degrees')} data-testid="sky-obj-degrees">{t('sky.obj.mode_degrees')}</button>
        </div>
      </div>
      <div className="field" role="group" aria-labelledby={`${uid}-dec`}>
        <span className="sky-lab" id={`${uid}-dec`}>{t('sky.obj.dec')}</span>
        <div className="sky-nboxes">
          <button type="button" className="sky-sign" aria-pressed={sign === -1} aria-label={sign === 1 ? t('sky.obj.sign_north') : t('sky.obj.sign_south')} onClick={() => setSign((x) => (x === 1 ? -1 : 1))} data-testid="sky-obj-sign">{sign === 1 ? '+' : '−'}</button>
          <Box id={`${uid}-dd`} value={f.dd} unit={t('sky.obj.unit_deg')} label={t('sky.obj.dec_degrees')} error={show('dd')} onChange={set('dd')} onBlur={touch('dd')} />
          <Box id={`${uid}-dm`} value={f.dm} unit={t('sky.obj.unit_arcmin')} label={t('sky.obj.dec_minutes')} error={show('dm')} onChange={set('dm')} onBlur={touch('dm')} />
          <Box id={`${uid}-ds`} value={f.ds} unit={t('sky.obj.unit_arcsec')} label={t('sky.obj.dec_seconds')} error={show('ds')} onChange={set('ds')} onBlur={touch('ds')} />
        </div>
        {eh('dd')}{eh('dm')}{eh('ds')}
      </div>
      <p className="hint-text sky-echo" data-testid="sky-obj-echo" role="status">{p.ra != null && p.dec != null ? t('sky.obj.echo', { ra: formatRa(p.ra), dec: formatDec(p.dec) }) : t('sky.obj.echo_wait')}</p>
      <div className="field">
        <label htmlFor={`${uid}-note`}>{t('sky.obj.note')}</label>
        <input id={`${uid}-note`} value={note} maxLength={500} autoComplete="off" onChange={(e) => setNote(e.target.value)} />
      </div>
      <p className="gate-why hint-text sky-why" id={`${uid}-why`} role="note">{tried && bad ? t('sky.obj.fix_first') : ''}</p>
      {err && <p className="err" role="alert" data-testid="sky-obj-err">{err}</p>}
      <div className="btnrow">
        <button type="button" className="grow" onClick={onCancel}>{t('sky.lists.cancel')}</button>
        <button type="submit" className="primary grow" data-testid="sky-obj-save" aria-disabled={busy} aria-describedby={`${uid}-why`}>{t('sky.obj.save')}</button>
      </div>
    </form>
  )
}
