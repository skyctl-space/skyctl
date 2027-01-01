import { api, Status, reportError } from '../api'
import { Display } from '../display'
import { Field, RangeField, Segmented, Switch } from './ui'
import { useStretch } from '../stretch'
import { noun, profileOf, why } from '../profile'
import { Why } from './Profile'
import { PictureCard } from './PictureCard'
import { useCard } from '../pictureCard'
import { t } from '../i18n'
import { useStatsPref } from '../statsPref'

/** How the picture is shown (display only: recordings are untouched). Opened from the picture's rail; it used to be a row in More. */
function DisplaySettings({ d, set, reset, status }: { d: Display; set: (p: Partial<Display>) => void; reset: () => void; status: Status | null }) {
  const [stretch, setStretch] = useStretch()
  const prof = profileOf(status)
  const noCorona = why(prof, 'corona')
  const noCircle = why(prof, 'edgeCircle')
  const Nn = noun(prof)[0].toUpperCase() + noun(prof).slice(1)
  const [stats, setStats] = useStatsPref()
  const noNames = why(prof, 'names') ?? (prof === 'moon' ? t('displaycard.names_moon_later') : null)
  return (
    <div>
      <div data-tour="stats-switch"><Switch label={t('stats.switch')} checked={stats.on} onChange={(on) => setStats({ on })} hint={t('stats.switch_hint')} /></div>
      <h2 className="subhead">{t('displaycard.image')}</h2>
      <Switch label={t('displaycard.auto_stretch')} checked={stretch} onChange={setStretch} hint={t('displaycard.brightens_dim_16_bit_frames')} />
      <Switch label={t('displaycard.prominence_view_software_coronagraph')} checked={!!status?.coronagraph?.enabled} disabled={!status?.sun || !!noCorona} describedBy="why-corona" onChange={(on) => api('PUT', '/coronagraph', { enabled: on, scale: status?.coronagraph?.scale ?? 1.03 }).catch((e) => reportError(e, t('displaycard.prominence_view')))} hint={status?.sun ? t('displaycard.blacks_out_the_sun_disc') : t('displaycard.needs_the_sun_in_view')} />
      <Why id="why-corona" text={noCorona} subject={t('displaycard.prominence_view')} />
      {status?.coronagraph?.enabled && <RangeField label={t('displaycard.mask_size')} value={status.coronagraph.scale} min={0.9} max={1.2} step={0.005} show={t('displaycard.scale_of_the_disc', { scale: Math.round(status.coronagraph.scale * 100) })} onChange={(v) => api('PUT', '/coronagraph', { enabled: true, scale: v }).catch((e) => reportError(e, t('displaycard.prominence_view')))} />}
      <RangeField label={t('displaycard.brightness')} value={d.brightness} min={0.3} max={4} step={0.05} show={d.brightness.toFixed(2)} onChange={(v) => set({ brightness: v })} />
      <RangeField label={t('displaycard.contrast')} value={d.contrast} min={0.3} max={4} step={0.05} show={d.contrast.toFixed(2)} onChange={(v) => set({ contrast: v })} />
      <RangeField label={t('displaycard.gamma')} value={d.gamma} min={0.3} max={3} step={0.05} show={d.gamma.toFixed(2)} onChange={(v) => set({ gamma: v })} />
      <Field label={t('displaycard.colour')}>
        {(id) => (
          <select id={id} value={d.tint} onChange={(e) => set({ tint: e.target.value as Display['tint'] })}>
            <option value="none">{t('displaycard.grayscale')}</option><option value="orange">{t('displaycard.h_alpha_orange')}</option><option value="red">{t('displaycard.deep_red')}</option>
          </select>
        )}
      </Field>
      <Switch label={t('displaycard.invert')} checked={d.invert} onChange={(on) => set({ invert: on })} />
      <h2 className="subhead">{t('displaycard.overlays')}</h2>
      <Switch label={t('displaycard.crosshair')} checked={d.crosshair} onChange={(on) => set({ crosshair: on })} />
      <Switch label={t('displaycard.rule_of_thirds_grid')} checked={d.grid} onChange={(on) => set({ grid: on })} />
      <div data-tour="names-switch"><Switch label={t('displaycard.names_on_the_picture')} checked={d.names && !noNames} disabled={!!noNames} describedBy="why-names" onChange={(on) => set({ names: on })} hint={noNames ? undefined : t('displaycard.names_hint')} /></div>
      <Why id="why-names" text={noNames} subject={t('displaycard.names_on_the_picture')} />
      {!noNames && <div className="gate-why hint-text" id="note-names" role="note" data-testid="names-note">{t('displaycard.names_note')}</div>}
      {d.names && !noNames && <Segmented label={t('displaycard.names_density')} value={d.namesDensity} onChange={(v) => set({ namesDensity: v })} options={[{ id: 'few', label: t('displaycard.names_few') }, { id: 'more', label: t('displaycard.names_more') }]} />}
      <Switch label={t('displaycard.show_overlays')} checked={d.overlays} onChange={(on) => set({ overlays: on })} hint={t('displaycard.off_shows_the_bare_image')} />
      <Switch label={t('displaycard.nn_edge_circle', { Nn })} checked={d.sunOutline} disabled={!!noCircle} describedBy="why-circle" onChange={(on) => set({ sunOutline: on })} />
      <Why id="why-circle" text={noCircle} subject={t('displaycard.nn_edge_circle', { Nn })} />
      <Switch label={t('displaycard.nn_centre_dot_and_arrow', { Nn })} checked={d.sunCentre} onChange={(on) => set({ sunCentre: on })} />
      <RangeField label={t('displaycard.bullseye_rings')} value={d.rings} min={0} max={8} step={1} show={d.rings ? String(d.rings) : 'off'} onChange={(v) => set({ rings: Math.round(v) })} />
      <RangeField label={t('displaycard.ring_size')} value={d.ringSize} min={3} max={50} step={1} show={`${d.ringSize}%`} onChange={(v) => set({ ringSize: Math.round(v) })} />
      <h2 className="subhead">{t('displaycard.stream')}</h2>
      <Field label={t('displaycard.preview_fps')} hint={t('displaycard.lower_saves_wi_fi')}>
        {(id) => <select id={id} value={d.fps} onChange={(e) => set({ fps: parseInt(e.target.value) })}>{[2, 5, 10, 15, 30].map((f) => <option key={f} value={f}>{f}</option>)}</select>}
      </Field>
      <p className="hint-text">{t('displaycard.zoom_use_the_and_buttons', { zoom: d.zoom.toFixed(1) })}</p>
      <button type="button" className="wide" onClick={reset}>{t('displaycard.reset_display')}</button>
    </div>
  )
}

/** A card on the picture, so the picture stays in view while it is adjusted. */
export function DisplayCard({ status, display, setDisplay, reset }: { status: Status | null; display: Display; setDisplay: (p: Partial<Display>) => void; reset: () => void }) {
  const [open, , closeIt] = useCard('display')
  if (!open) return null
  return (
    <PictureCard id="display" title={t('displaycard.display')} label={t('displaycard.display')} testId="display-card" home="right" onClose={closeIt}>
      <DisplaySettings d={display} set={setDisplay} reset={reset} status={status} />
    </PictureCard>
  )
}
