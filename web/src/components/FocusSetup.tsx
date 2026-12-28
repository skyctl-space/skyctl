import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, Field, Segmented, Switch, useAction } from './ui'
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

/** Setup > Refocus during a recording (D7): off by default; every N minutes (the default trigger) or when the picture gets softer. */
export function RefocusSetup({ status }: { status: Status }) {
  const { err, run } = useAction()
  const r = status.focuser?.refocus
  if (!r) return null
  const put = (body: Record<string, unknown>) => run(() => api('PUT', '/focuser/autofocus/during-recording', body))
  const off = r.enabled ? null : t('focustab.rf_off_reason')
  return (
    <div className="focus-refocus-setup" data-testid="refocus-setup">
      <Switch label={t('focustab.rf_switch')} checked={r.enabled} onChange={(v) => put({ enabled: v })} hint={t('focustab.rf_switch_hint')} />
      <p className="hint-text">{t('focustab.rf_when')}</p>
      <Segmented label={t('focustab.rf_when')} value={r.trigger} onChange={(v) => put({ trigger: v })}
        options={[{ id: 'interval', label: t('focustab.rf_trig_interval'), off }, { id: 'softer', label: t('focustab.rf_trig_softer'), off }]} />
      {r.trigger === 'interval'
        ? (
          <>
            <p className="hint-text">{t('focustab.rf_every')}</p>
            <Segmented label={t('focustab.rf_every')} value={String(r.interval_min)} onChange={(v) => put({ interval_min: Number(v) })}
              options={[30, 60, 90, 120].map((m) => ({ id: String(m), label: t('focustab.rf_min', { min: m }), off }))} />
            <p className="hint-text">{t('focustab.rf_hint_interval')}</p>
          </>
        )
        : (
          <>
            <p className="hint-text">{t('focustab.rf_softer_label')}</p>
            <Segmented label={t('focustab.rf_softer_label')} value={String(r.softer_pct)} onChange={(v) => put({ softer_pct: Number(v) })}
              options={[10, 15, 25].map((p) => ({ id: String(p), label: t('focustab.rf_pct', { pct: p }), off }))} />
            <p className="hint-text">{t('focustab.rf_hint_softer')}</p>
          </>
        )}
      <ErrorLine error={err} />
    </div>
  )
}
