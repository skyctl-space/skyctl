import { CameraCatalog, CameraLive, Datasheets, DeviceKind, FocuserCatalog, FocuserLive, MountCatalog, MountLive, deviceImage } from '../datasheet'
import { t } from '../i18n'

type Row = [string, string | number | undefined | null]
const has = (v: unknown) => v !== undefined && v !== null && v !== '' && !(Array.isArray(v) && v.length === 0)
const list = (v?: string | string[]) => (Array.isArray(v) ? v.join(', ') : v)
const yn = (v?: boolean) => (v === undefined ? undefined : v ? 'yes' : 'no')

/** A serial port as a person reads it: `/dev/serial/by-id/usb-Vendor_Product_SERIAL-if00-port0` becomes "Vendor Product" (the adapter's serial number stays out of the screen). */
export function portLabel(port?: string | null): string | undefined {
  if (!port) return undefined
  const m = port.match(/\/dev\/serial\/by-id\/usb-(.+)_[^_]+-if\d+/)
  return m ? m[1].replace(/_/g, ' ') : port
}

function cameraRows(live: CameraLive = {}, cat: CameraCatalog | null | undefined): { title: string; facts: string; unit: Row[]; spec: Row[] } {
  const size = live.width && live.height ? `${live.width}×${live.height}` : undefined
  const facts = [size, has(live.pixel_um) ? `${live.pixel_um} µm` : undefined, has(live.bits) ? `${live.bits}-bit` : undefined, live.color === undefined ? undefined : live.color ? 'colour' : 'mono', live.cooled ? 'cooled' : undefined].filter(has).join(' · ')
  return {
    title: live.model || cat?.model || t('devicecard.camera'),
    facts,
    unit: [[t('devicecard.model'), live.model], [t('devicecard.sensor'), live.sensor], [t('devicecard.resolution'), size], [t('devicecard.pixel_size'), has(live.pixel_um) ? `${live.pixel_um} µm` : undefined], [t('devicecard.bit_depth'), live.bits], [t('devicecard.colour'), live.color === undefined ? undefined : live.color ? 'colour' : 'mono'], [t('devicecard.cooled'), yn(live.cooled)], [t('devicecard.serial'), live.serial]],
    spec: cat ? [[t('devicecard.maker'), cat.vendor], [t('devicecard.model'), cat.model], [t('devicecard.sensor'), cat.sensor], [t('devicecard.sensor_size'), cat.sensor_size_mm], [t('devicecard.resolution'), cat.resolution], [t('devicecard.pixel_size'), has(cat.pixel_um) ? `${cat.pixel_um} µm` : undefined], ['ADC', has(cat.adc_bits) ? `${cat.adc_bits}-bit` : undefined], [t('devicecard.max_fps_full_frame'), cat.max_fps_full_res], [t('devicecard.full_well'), has(cat.full_well_e) ? `${cat.full_well_e} e⁻` : undefined], [t('devicecard.read_noise'), has(cat.read_noise_e) ? `${cat.read_noise_e} e⁻` : undefined], [t('devicecard.high_conversion_gain_from'), cat.hcg_gain ?? undefined], [t('devicecard.unity_gain'), cat.unity_gain], [t('devicecard.peak_qe'), has(cat.qe_peak_pct) ? `${cat.qe_peak_pct} %` : undefined]] : [],
  }
}

function mountRows(live: MountLive = {}, cat: MountCatalog | null | undefined): { title: string; facts: string; unit: Row[]; spec: Row[] } {
  const facts = [portLabel(live.port)].filter(has).join(' · ') // tracking is the Mount header's: one owner
  return {
    title: cat?.model ? `${cat.vendor ? cat.vendor + ' ' : ''}${cat.model}` : live.model || t('devicecard.mount'),
    facts,
    unit: [[t('devicecard.model'), live.model], [t('devicecard.port'), portLabel(live.port)], [t('devicecard.sky_tracking'), live.tracking === undefined ? undefined : live.tracking ? 'on' : 'off']],
    spec: cat ? [[t('devicecard.maker'), cat.vendor], [t('devicecard.model'), cat.model], [t('devicecard.payload'), has(cat.payload_kg) ? `${cat.payload_kg} kg${has(cat.payload_with_counterweight_kg) ? t('devicecard.payload_with_counterweight_kg_kg', { payload_with_counterweight_kg: cat.payload_with_counterweight_kg }) : ''}` : undefined], [t('devicecard.weight'), has(cat.weight_kg) ? t('devicecard.weight_kg_kg', { weight_kg: cat.weight_kg }) : undefined], [t('devicecard.modes'), list(cat.modes)], [t('devicecard.guide_rates'), list(cat.guide_rates)], [t('devicecard.tracking_rates'), list(cat.tracking_rates)], [t('devicecard.power'), cat.power], [t('devicecard.ports'), list(cat.ports)]] : [],
  }
}

function focuserRows(live: FocuserLive = {}, cat: FocuserCatalog | null | undefined): { title: string; facts: string; unit: Row[]; spec: Row[] } {
  const facts = [has(live.position) && has(live.max_step) ? t('devicecard.position_of_max_step', { position: live.position, max_step: live.max_step }) : undefined, has(live.temperature_c) ? `${live.temperature_c!.toFixed(1)} °C` : undefined].filter(has).join(' · ')
  const connection = live.driver === 'eaf' ? t('devicecard.usb_hid') : live.driver === 'simulator' ? 'simulated' : live.driver
  return {
    title: live.model || cat?.model || t('devicecard.focuser'),
    facts,
    unit: [[t('devicecard.model'), live.model], [t('devicecard.firmware'), live.firmware], [t('devicecard.connection'), connection], [t('devicecard.position'), live.position], [t('devicecard.maximum_position'), live.max_step], [t('devicecard.hardware_limit'), live.hardware_max_step], [t('devicecard.backlash'), has(live.backlash) ? t('devicecard.backlash_steps', { backlash: live.backlash }) : undefined], [t('devicecard.direction'), live.reverse === undefined ? undefined : live.reverse ? 'reversed' : 'normal'], [t('devicecard.beep'), yn(live.beep)], [t('devicecard.temperature'), has(live.temperature_c) ? t('devicecard.temperature_c_c_the_focuser', { temperature_c: live.temperature_c!.toFixed(1) }) : undefined]],
    spec: cat ? [[t('devicecard.maker'), cat.vendor], [t('devicecard.model'), cat.model]] : [],
  }
}

function Spec({ title, rows }: { title: string; rows: Row[] }) {
  const shown = rows.filter(([, v]) => has(v))
  if (!shown.length) return null
  return (
    <>
      <h2 className="subhead">{title}</h2>
      <dl className="specs">
        {shown.map(([k, v]) => (<div key={k}><dt>{k}</dt><dd>{String(v)}</dd></div>))}
      </dl>
    </>
  )
}

/**
 * Compact, collapsed-by-default card for the connected camera or mount: line art plus a few facts,
 * expanding to a datasheet. Shows only the fields it was given, so it works with any subset (or none).
 */
export function DeviceCard<K extends DeviceKind>({ kind, data }: { kind: K; data: Datasheets[K] }) {
  const cat = data.catalog
  const r = kind === 'camera' ? cameraRows(data.live as CameraLive, cat as CameraCatalog | null | undefined) : kind === 'focuser' ? focuserRows(data.live as FocuserLive, cat as FocuserCatalog | null | undefined) : mountRows(data.live as MountLive, cat as MountCatalog | null | undefined)
  const notes = cat?.notes
  const hcgNote = kind === 'camera' ? (cat as CameraCatalog | null | undefined)?.hcg_note : undefined
  const sources = cat?.sources
  return (
    <details className="devcard">
      <summary>
        <img className={`dev-img ${cat?.image ? '' : 'is-line'}`} src={deviceImage(kind, cat?.image)} alt="" width="84" height="60" />
        <span className="dev-main"><b>{r.title}</b>{r.facts && <span className="dev-facts">{r.facts}</span>}</span>
        <svg className="chev" viewBox="0 0 12 12" width="14" height="14" aria-hidden="true"><path d="M2 4l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>
        <span className="sr-only">{t('devicecard.datasheet')}</span>
      </summary>
      <div className="devcard-body">
        {cat?.image && <img className="dev-hero" src={deviceImage(kind, cat.image)} alt={r.title} loading="lazy" />}
        <Spec title={t('devicecard.this_unit')} rows={r.unit} />
        <Spec title={t('devicecard.datasheet')} rows={r.spec} />
        {!cat && <p className="hint-text">{t('devicecard.no_datasheet_is_available_for')}</p>}
        {has(hcgNote) && <p className="hint-text">{hcgNote}</p>}
        {has(notes) && <p className="hint-text">{notes}</p>}
        {has(sources) && <p className="hint-text">{t('devicecard.sources_sources', { sources: sources!.join('; ') })}</p>}
      </div>
    </details>
  )
}
