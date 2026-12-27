import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, Field, Switch, useAction } from './ui'
import { fineRange } from './FocusOps'
import { t } from '../i18n'

/**
 * Setup > Autofocus: the two ranges (Find focus, Refocus: learned or set) and the score switch; Focus after the flip shown read-only with the way to
 * the Aim tab, where it belongs. Points and bursts per sweep are not here: they are for the API (D4).
 */
export function AutofocusSetup({ status, openFlip }: { status: Status; openFlip?: () => void }) {
  const { err, run } = useAction()
  const f = status.focuser!
  const r = f.ranges ?? { find: 400, find_set: false, refocus: 100, refocus_set: false, refocus_learned: false }
  const [find, setFind] = useState(String(r.find))
  const [refocus, setRefocus] = useState(String(r.refocus))
  useEffect(() => setFind(String(r.find)), [r.find])
  useEffect(() => setRefocus(String(r.refocus)), [r.refocus])
  const put = (body: { find?: number; refocus?: number }) => run(() => api('PUT', '/focuser/autofocus/ranges', body))
  const fa = status.flip_autofocus
  const how = r.refocus_set ? t('focustab.range_set') : r.refocus_learned ? t('focustab.range_learned', { width: f.found?.width ?? r.refocus }) : t('focustab.range_default')
  const on = !!status.focus?.enabled
  return (
    <div className="focus-autofocus-setup">
      <div className="grid2">
        <Field label={t('focustab.range_find_label')} hint={r.find_set ? t('focustab.range_set') : t('focustab.range_default_find')}>{(id) => <input id={id} type="number" inputMode="numeric" min={50} max={2000} value={find} onChange={(e) => setFind(e.target.value)} />}</Field>
        <Field label={t('focustab.range_refocus_label')} hint={how}>{(id) => <input id={id} type="number" inputMode="numeric" min={20} max={500} value={refocus} onChange={(e) => setRefocus(e.target.value)} />}</Field>
      </div>
      <div className="btnrow tight">
        <button type="button" className="grow" disabled={find === String(r.find) && refocus === String(r.refocus)} onClick={() => put({ find: find === String(r.find) ? undefined : parseInt(find, 10), refocus: refocus === String(r.refocus) ? undefined : parseInt(refocus, 10) })}>{t('focustab.range_apply')}</button>
        <button type="button" className="quiet grow" disabled={!r.find_set && !r.refocus_set} onClick={() => put({ find: 0, refocus: 0 })}>{t('focustab.range_automatic')}</button>
      </div>
      <p className="hint-text">{t('focustab.range_fine_hint', { fine: fineRange(r.find) })}</p>
      <Switch label={t('focusassist.show_the_score')} checked={on} onChange={(v) => run(() => api('PUT', '/focus', { enabled: v }))} hint={t('focustab.score_switch_hint')} />
      <p className="hint-text fo-flip-row" data-testid="focus-flip-row">
        {fa?.enabled ? t('focustab.flip_on', { span: fa.span }) : t('focustab.flip_off')}
        {openFlip && <>{' '}<button type="button" className="linklike" onClick={openFlip}>{t('focustab.flip_link')}</button></>}
      </p>
      <ErrorLine error={err} />
    </div>
  )
}
