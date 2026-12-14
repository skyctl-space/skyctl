import { api, Status } from '../api'
import { isCentred, isFull } from '../region'
import { RegionApi, regionWhy } from './RegionPanel'
import { ErrorLine, Segmented, useAction } from './ui'
import { t, rich } from '../i18n'

/** Region of interest: read out only part of the sensor for a higher frame rate. The presets are centred and instant; Region... chooses any window by dragging. */
export function RoiControl({ status, region }: { status: Status | null; region: RegionApi }) {
  const { err, busy, run } = useAction()
  const r = status?.roi
  if (!r) return <p className="hint-text">{t('roicontrol.this_camera_cannot_report_its')}</p>
  const rect = { x: r.x, y: r.y, w: r.width, h: r.height }
  const sensor = { w: r.sensor_width, h: r.sensor_height }
  const centred = isCentred(rect, sensor, r.limits)
  const frac = isFull(rect, sensor, r.limits) ? '1' : String(Math.round((r.width / r.sensor_width) * 100) / 100)
  const known = ['1', '0.75', '0.5', '0.25']
  const bin0 = Math.max(1, status?.camera?.binning ?? 1)
  const [pw, ph, px, py] = [r.width, r.height, r.x, r.y].map((v) => Math.round(v / bin0))
  const idle = status?.capture.state === 'idle'
  const why = regionWhy(status)
  const modes = status?.camera?.binning_modes ?? [1]
  const bin = status?.camera?.binning ?? 1
  return (
    <div>
      {modes.length > 1 && (
        <>
          <div className="sub-h" aria-hidden="true">{t('roicontrol.binning')}</div>
          <Segmented label={t('roicontrol.binning')} value={String(bin)} onChange={(v) => { if (idle && !busy) run(() => api('PUT', '/camera/binning', { bin: parseInt(v, 10) })) }} disabled={!idle}
            options={modes.map((m) => ({ id: String(m), label: m === 1 ? t('roicontrol.none') : `${m}×${m}` }))} />
          <div className="hint-text">{t('roicontrol.the_camera_adds_up')}{' '}{bin > 1 ? `${bin}×${bin}` : 'neighbouring'} {' '}{t('roicontrol.pixels_smaller_pictures_more_signal')}{!idle ? t('roicontrol.not_while_recording') : ''}</div>
        </>
      )}
      <div className="sub-h" aria-hidden="true">{t('roicontrol.region_size')}</div>
      <Segmented label={t('roicontrol.frame_size')} value={centred && known.includes(frac) ? frac : ''} onChange={(v) => { if (idle && !busy) run(() => api('PUT', '/camera/roi', { fraction: parseFloat(v) })) }}
        options={[{ id: '1', label: t('roicontrol.full') }, { id: '0.75', label: '75 %' }, { id: '0.5', label: '50 %' }, { id: '0.25', label: '25 %' }]} />
      <div className="btnrow">
        <button type="button" className="grow" disabled={!!why} aria-describedby={why ? 'why-region-cam' : undefined} onClick={region.start}>{t('roicontrol.region')}</button>
      </div>
      {why && <div className="gate-why hint-text" id="why-region-cam" role="note">{rich('roicontrol.region_is_off_why', { why })}</div>}
      <div className="hint-text">{t('roicontrol.now_pw_ph', { pw, ph })}{isFull(rect, sensor, r.limits) ? '' : centred ? t('roicontrol.centred') : t('roicontrol.at_px_py', { px, py })} {' '}{t('roicontrol.of_sensor_width_sensor_height', { sensor_width: Math.floor(r.sensor_width / bin), sensor_height: Math.floor(r.sensor_height / bin) })}{bin > 1 ? t('roicontrol.bin_bin2_binned_sizes_and', { bin, bin2: bin }) : ''}{t('roicontrol.the_presets_are_centred_region')}{!idle ? t('roicontrol.not_while_recording') : ''}</div>
      <ErrorLine error={err} />
    </div>
  )
}
