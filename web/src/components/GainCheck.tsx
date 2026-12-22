import { api, Status } from '../api'
import { ErrorLine, ToneIcon, useAction } from './ui'
import { t } from '../i18n'

const value = (status: Status | null, id: string) => status?.camera?.controls.find((c) => c.id === id)?.value

/** Deep sky: the camera's gain or offset was last set under another profile (`camera.gain_unchecked`). One line that says the values, and one button that
 *  keeps them (writing the gain the camera already has counts as the person's check). Nothing changes by itself. */
export function GainCheck({ status }: { status: Status | null }) {
  const { err, busy, run } = useAction()
  const gain = value(status, 'gain'), offset = value(status, 'offset')
  if (!status?.camera?.gain_unchecked) return null
  const id = gain != null ? 'gain' : 'offset'
  const keep = gain ?? offset
  return (
    <div className="warn-text gain-check" data-testid="gain-check" role="note">
      <ToneIcon tone="warn" size={12} />
      <div>
        {t('gaincheck.not_set_under_deep_sky', { gain: gain != null ? String(Math.round(gain)) : '-', offset: offset != null ? String(Math.round(offset)) : '-' })}{' '}
        <button type="button" className="quiet" disabled={busy || keep == null} onClick={() => { void run(() => api('PUT', '/camera/control', { id, value: keep })) }}>{t('gaincheck.keep')}</button>
        <ErrorLine error={err} />
      </div>
    </div>
  )
}
