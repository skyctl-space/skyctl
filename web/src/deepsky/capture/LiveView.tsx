import { useState } from 'react'
import { api } from '../../api'
import { Histogram } from '../../components/Histogram'
import { ExposureBar, ModeSwitch, useExposureProgress } from '../../components/LongExposure'
import { ErrorLine, useAction } from '../../components/ui'
import { useExposureMode } from '../../exposureMode'
import { t } from '../../i18n'
import { useStretchMode, type StretchMode } from '../../stretch'
import type { PanelCtx } from '../../shell/types'
import { ExposureSelect } from './Exposure'

const STRETCH: StretchMode[] = ['off', 'auto', 'faint']

function Picture() {
  return <img className="ds-picture" src="/stream.mjpg?fps=4" alt={t('deepsky.p_live_view')} draggable={false} />
}

/** The picture with what is needed to judge it: a test exposure, the stretch of the screen (the files stay raw) and the histogram of the raw frame. */
function Tools({ c }: { c: PanelCtx }) {
  const status = c.status
  const cam = status?.camera
  const [mode] = useExposureMode()
  const [stretch, setStretch] = useStretchMode()
  const [histogram, setHistogram] = useState(false)
  const progress = useExposureProgress(status)
  const { err, busy, run } = useAction()
  const idle = !status || status.capture.state === 'idle'
  const still = mode === 'long' && !!cam?.manual_exposure
  return (
    <>
      <div className="lv-stage">
        <Picture />
        {/* one column over the picture, so that what lies on it never covers each other (top: what the camera does; bottom: the histogram) */}
        <div className="lv-over">
          <div className="lv-top">
            {still && idle && !cam?.picture_ready && !progress && <span className="lv-chip">{t('deepsky.no_picture_yet')}</span>}
            {progress && <ExposureBar p={progress} />}
          </div>
          {cam && histogram && cam.histogram.length > 0 && <div className="lv-hist" data-testid="ds-histogram"><Histogram bins={cam.histogram} saturated={cam.saturated} rgb={cam.histogram_rgb} saturatedRgb={cam.saturated_rgb} /></div>}
        </div>
      </div>
      <div className="lv-tools">
        <ModeSwitch status={status} />
        <ExposureSelect status={status} disabled={!idle} run={(f) => void run(f)} />
        <button type="button" data-testid="ds-expose" disabled={!still || !idle || busy || !!progress} aria-describedby={still ? undefined : 'ds-expose-why'} onClick={() => void run(() => api('POST', '/camera/expose'))}>{t('deepsky.test_exposure')}</button>
        <div className="seg" role="radiogroup" aria-label={t('deepsky.stretch')}>
          {STRETCH.map((m) => <button key={m} type="button" role="radio" aria-checked={stretch === m} className={stretch === m ? 'on' : ''} onClick={() => setStretch(m)}>{t(`deepsky.stretch_${m}`)}</button>)}
        </div>
        <button type="button" aria-pressed={histogram} onClick={() => setHistogram(!histogram)}>{t('deepsky.histogram')}</button>
      </div>
      {!still && idle && <p className="hint-text" id="ds-expose-why" data-why="">{t('deepsky.why_not_still')}</p>}
      <ErrorLine error={err} />
    </>
  )
}

/** A phone shows the picture only (and how far the exposure is): it acts on nothing. */
export const LiveViewBody = ({ c }: { c: PanelCtx }) => (c.phone ? <Picture /> : <Tools c={c} />)
