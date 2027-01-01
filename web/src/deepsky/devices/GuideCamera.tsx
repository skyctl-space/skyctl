import { useEffect, useId, useRef, useState } from 'react'
import { api, GuideCameraStatus, Status } from '../../api'
import { ErrorLine, ToneIcon, useAction, useAgainWhileEmpty } from '../../components/ui'
import { ShowSimulators, useShowSimulators, visibleDevices } from '../../components/simulators'
import { t } from '../../i18n'

interface Found { driver: string; id: string; name: string; in_use_as: 'main' | 'guide' | null }

/** The guide camera's found list: a camera that is open as the main camera is shown greyed with its reason, never hidden. */
export function GuideConnect() {
  const { err, busy, run } = useAction()
  const [list, setList] = useState<Found[] | null>(null)
  const [showSim] = useShowSimulators()
  const shown = list && visibleDevices(list, showSim)
  const why = useId()
  const rescan = () => run(async () => setList(await api<Found[]>('GET', '/guide-camera/list')))
  useEffect(() => { void rescan() }, []) // eslint-disable-line react-hooks/exhaustive-deps
  useAgainWhileEmpty(shown?.length === 0, () => { void api<Found[]>('GET', '/guide-camera/list').then(setList).catch(() => {}) })
  return (
    <>
      {shown?.length === 0 && <p className="hint-text">{t('deepsky.devices.guide_none_found')}</p>}
      {shown?.map((d) => {
        const taken = d.in_use_as === 'main'
        return (
          <div key={`${d.driver}|${d.id}`} className="ds-guide-found">
            <button type="button" disabled={busy || taken} aria-describedby={taken ? `${why}-${d.id}` : undefined} onClick={() => run(() => api('POST', '/guide-camera/connect', { driver: d.driver, id: d.id }))}>{t('deepsky.devices.connect_name', { name: d.name })}</button>
            {taken && <p id={`${why}-${d.id}`} className="gate-why hint-text" role="note">{t('deepsky.devices.guide_in_use_main')}</p>}
          </div>
        )
      })}
      <ShowSimulators id="ds-sim-guide" />
      <button type="button" className="quiet" onClick={rescan}>{t('deepsky.devices.rescan')}</button>
      <ErrorLine error={err} />
    </>
  )
}

const num = (v: number | null | undefined) => (v == null ? '' : String(v))

/** Exposure, gain, binning and the guide optics of the open guide camera, sent together with one Apply. Recording does not block them. */
export function GuideSettings({ g, mainFocal }: { g: GuideCameraStatus; mainFocal: number | null }) {
  const { err, busy, run } = useAction()
  const [exp, setExp] = useState(num(g.exposure_s))
  const [gain, setGain] = useState(num(g.gain))
  const [focal, setFocal] = useState(num(g.focal_mm))
  const [pixel, setPixel] = useState(num(g.pixel_um))
  // what the person has typed and not yet sent, field by field: a preset button or an answer from the box never takes another field's text away
  const [typed, setTyped] = useState<string[]>([])
  const dirty = typed.length > 0
  const sameWhy = useId()
  // every field the person has not typed in follows the box
  useEffect(() => {
    if (!typed.includes('exposure_s')) setExp(num(g.exposure_s))
    if (!typed.includes('gain')) setGain(num(g.gain))
    if (!typed.includes('focal_mm')) setFocal(num(g.focal_mm))
    if (!typed.includes('pixel_um')) setPixel(num(g.pixel_um))
  }, [g.exposure_s, g.gain, g.focal_mm, g.pixel_um, typed])
  const touch = (k: string) => setTyped((cur) => (cur.includes(k) ? cur : [...cur, k]))
  const edit = (k: string, set: (v: string) => void) => (e: { target: { value: string } }) => { set(e.target.value); touch(k) }
  const put = (body: Record<string, number>) => run(async () => { await api('PUT', '/guide-camera/settings', body); setTyped((cur) => cur.filter((k) => !(k in body))) })
  const apply = () => {
    const body: Record<string, number> = {}
    const add = (k: string, v: string, was: number | null) => { if (v.trim() !== '' && Number(v) !== was) body[k] = Number(v) }
    add('exposure_s', exp, g.exposure_s); add('gain', gain, g.gain); if (!g.focal_from_setup) add('focal_mm', focal, g.focal_mm); add('pixel_um', pixel, g.pixel_um)
    if (Object.keys(body).length === 0) { setTyped([]); return Promise.resolve() }
    return put(body)
  }
  return (
    <div className="ds-guide-settings" data-testid="ds-guide-settings">
      <div className="ds-guide-fields">
        <label>{t('deepsky.devices.guide_exposure')}
          <input type="number" inputMode="decimal" min={0.1} max={10} step={0.1} value={exp} onChange={edit('exposure_s', setExp)} />
        </label>
        <div className="seg" role="group" aria-label={t('deepsky.devices.guide_exposure_presets')}>
          {[0.5, 1, 2, 4].map((s) => <button key={s} type="button" disabled={busy} className={g.exposure_s === s ? 'on' : ''} aria-pressed={g.exposure_s === s} onClick={() => put({ exposure_s: s })}>{t('deepsky.devices.guide_seconds', { s })}</button>)}
        </div>
        <label>{t('deepsky.devices.guide_gain')}
          <input type="number" inputMode="decimal" step={1} value={gain} onChange={edit('gain', setGain)} />
        </label>
        {g.binning_modes.length > 1 && (
          <div className="seg" role="radiogroup" aria-label={t('deepsky.devices.guide_binning')}>
            {g.binning_modes.map((b) => <button key={b} type="button" role="radio" aria-checked={g.binning === b} disabled={busy} className={g.binning === b ? 'on' : ''} onClick={() => put({ binning: b })}>{t('deepsky.devices.guide_binning_n', { n: b })}</button>)}
          </div>
        )}
        {!g.focal_from_setup && (<>
        <label>{t('deepsky.devices.guide_focal')}
          <input type="number" inputMode="decimal" min={10} max={5000} step={1} value={focal} onChange={edit('focal_mm', setFocal)} />
        </label>
        <button type="button" className="quiet" disabled={busy || mainFocal == null} aria-describedby={mainFocal == null ? sameWhy : undefined} onClick={() => { setFocal(String(Math.round(mainFocal!))); touch('focal_mm') }}>{t('deepsky.devices.guide_same_scope')}</button>
        {mainFocal == null && <p id={sameWhy} className="gate-why hint-text" role="note">{t('deepsky.devices.guide_same_scope_why')}</p>}
        </>)}
        <label>{t('deepsky.devices.guide_pixel')}
          <input type="number" inputMode="decimal" min={0.5} max={30} step={0.01} value={pixel} onChange={edit('pixel_um', setPixel)} />
        </label>
        <button type="button" disabled={busy || !dirty} onClick={apply}>{t('deepsky.devices.guide_apply')}</button>
      </div>
      <ErrorLine error={err} />
    </div>
  )
}

/** The Guide camera row of a phone's Devices: what is connected and its scale, nothing to press. The Inspector (GuideInspector) connects and sets it up (ADR 0083). */
export function GuideCameraDevice({ status }: { status: Status }) {
  const g = status.guide_camera
  const label = t('deepsky.devices.guide_camera')
  return (
    <section className="ds-device" aria-label={label} data-device="guide_camera">
      <h3>{label}</h3>
      <p className="ds-device-state"><ToneIcon tone={g ? 'ok' : 'off'} size={12} /> {g?.name ?? t('deepsky.devices.not_connected')}</p>
      {g && <p className="hint-text" data-testid="ds-guide-scale">{g.scale_arcsec_px != null ? t('deepsky.devices.guide_scale_line', { scale: g.scale_arcsec_px.toFixed(2) }) : t('deepsky.devices.guide_scale_unset')}</p>}
    </section>
  )
}

/** The guide picture: `/guide.jpg` read about as often as the loop makes one (every second until the first), only while a guide camera is connected, the page is shown and the panel is on screen. Read only. */
export function GuidePicture({ g }: { g: GuideCameraStatus }) {
  const [url, setUrl] = useState<string | null>(null)
  const last = useRef<string | null>(null)
  const period = Math.max(1000, Math.round(g.exposure_s * 1000))
  useEffect(() => {
    let live = true
    let timer: ReturnType<typeof setTimeout>
    const tick = async () => {
      try {
        if (!document.hidden) {
          const r = await fetch(`/guide.jpg?t=${Date.now()}`, { cache: 'no-store' })
          if (r.status === 200 && live) {
            const u = URL.createObjectURL(await r.blob())
            if (last.current) URL.revokeObjectURL(last.current)
            last.current = u
            setUrl(u)
          }
        }
      } catch { /* the next turn tries again */ }
      // before the first picture the loop's period is no guide: the next one may be long after it was made
      if (live) timer = setTimeout(tick, last.current ? period : 1000)
    }
    void tick()
    return () => { live = false; clearTimeout(timer) }
  }, [period])
  useEffect(() => () => { if (last.current) URL.revokeObjectURL(last.current) }, [])
  return url
    ? <img className="ds-guide-picture" data-testid="ds-guide-picture" src={url} alt={t('deepsky.guiding.picture_alt')} />
    : <p className="hint-text" data-testid="ds-guide-wait">{t('deepsky.guiding.waiting')}</p>
}
