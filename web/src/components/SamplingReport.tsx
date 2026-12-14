import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { useSetting } from '../settings'
import { Disclosure, Segmented, ToneIcon } from './ui'
import { t, rich } from '../i18n'

interface Suggestion { kind: string; label: string; new_scale_arcsec: number; new_f_ratio: number | null; pixels_across_detail: number; verdict: string; fits: boolean | null; note: string }
interface Report {
  ready: boolean
  message?: string
  scale_arcsec_per_px?: number
  f_ratio?: number | null
  detail_arcsec?: number
  pixels_across_detail?: number
  verdict?: 'under' | 'good' | 'over' | 'well_over'
  headline?: string
  details?: string[]
  field_of_view_arcmin?: [number, number] | null
  target?: { name: string; size_px: number; fits: boolean | null } | null
  suggestions?: Suggestion[]
  needs_aperture?: boolean
}
type Seeing = 'good' | 'average' | 'poor'

const VERDICT: Record<string, { word: string; tone: 'ok' | 'info' | 'warn' }> = {
  under: { word: 'under-sampled', tone: 'warn' },
  good: { get word() { return t('samplingreport.about_right') }, tone: 'ok' },
  over: { get word() { return t('samplingreport.a_little_over_sampled') }, tone: 'info' },
  well_over: { get word() { return t('samplingreport.well_over_sampled') }, tone: 'info' },
}

/**
 * Is the camera and telescope combination under-sampled, about right or over-sampled for what is imaged and the seeing there is? Written to be
 * encouraging, not strict: the "about right" band is wide, over-sampling is described as a cost and not a fault, and nothing here changes anything
 * (a suggestion is a suggestion). Computed by the recorder (`GET /api/optics/sampling`), drawn here.
 */
export function SamplingReport({ status }: { status: Status | null }) {
  const [seeing, setSeeing] = useSetting<Seeing>('optics.seeing', 'average')
  const [r, setR] = useState<Report | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const o = status?.optics
  // asked again when what it is made from changes
  const key = [o?.effective_focal_mm, o?.pixel_size_um, o?.binning, status?.profile, o?.setup?.active, status?.camera?.width, status?.camera?.height, o?.target_radius_arcsec, seeing].join('|')
  useEffect(() => {
    let live = true
    api<Report>('GET', `/optics/sampling?seeing=${seeing}`).then((x) => { if (live) { setR(x); setErr(null) } }).catch((e: Error) => { if (live) setErr(e.message) })
    return () => { live = false }
  }, [key]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!o) return null
  const v = r?.ready && r.verdict ? VERDICT[r.verdict] : null
  return (
    <Disclosure title={t('samplingreport.sampling_report')} summary={v ? v.word : r && !r.ready ? t('samplingreport.needs_more_information') : ''}>
      <p className="hint-text">{t('samplingreport.are_your_pixels_the_right')}</p>
      <Segmented<Seeing> label={t('samplingreport.seeing_tonight')} value={seeing} onChange={setSeeing} options={[{ id: 'good', label: t('samplingreport.good_about_1') }, { id: 'average', label: t('samplingreport.average_about_2') }, { id: 'poor', label: t('samplingreport.poor_about_3_5') }]} />
      {err && <p className="hint-text" role="note">{t('samplingreport.could_not_make_the_report', { err })}</p>}
      {r && !r.ready && <p className="hint-text" role="note">{r.message}</p>}
      {r?.ready && v && (
        <div className="sampling" role="region" aria-label={t('samplingreport.sampling_report')}>
          <p className="sampling-head"><ToneIcon tone={v.tone} size={14} /> <b>{r.headline}</b></p>
          <p className="hint-text">{rich('samplingreport.image_scale_scale_arcsec_per', { scale_arcsec_per_px: r.scale_arcsec_per_px })}{r.f_ratio ? <>, f/<b>{r.f_ratio}</b></> : null}{t('samplingreport.pixels_across_detail_pixels_across', { pixels_across_detail: r.pixels_across_detail, detail_arcsec: r.detail_arcsec })}{r.field_of_view_arcmin ? <> {' '}{t('samplingreport.field_of_view_field_of', { field_of_view_arcmin: r.field_of_view_arcmin[0], field_of_view_arcmin2: r.field_of_view_arcmin[1] })}</> : null}</p>
          {r.details?.map((d, i) => <p key={i} className="hint-text">{d}</p>)}
          {(!r.suggestions || r.suggestions.length === 0) && !r.details?.some((d) => /Nothing to change/.test(d)) && (
            <p className="hint-text sampling-none" role="note">
              <ToneIcon tone={r.verdict === 'good' ? 'ok' : 'info'} size={14} /> {r.verdict === 'good' && r.target?.fits !== false
                ? <b>{t('samplingreport.nothing_to_change_this_combination')}</b>
                : <b>{t('samplingreport.no_option_we_know_of')}</b>}
            </p>
          )}
          {r.suggestions && r.suggestions.length > 0 && (
            <>
              <p className="hint-text">{rich('samplingreport.options_that_would_change_it')}</p>
              <ul className="sampling-sugg">
                {r.suggestions.map((s, i) => (
                  <li key={i}>
                    {rich('samplingreport.label_new_scale_arcsec_per', { label: s.label, new_scale_arcsec: s.new_scale_arcsec })}{s.new_f_ratio ? `, f/${s.new_f_ratio}` : ''}{t('samplingreport.pixels_across_detail_pixels_across_2', { pixels_across_detail: s.pixels_across_detail, word: VERDICT[s.verdict]?.word ?? s.verdict })}{s.fits === true ? t('samplingreport.the_whole_target_fits') : s.fits === false ? t('samplingreport.the_target_still_does_not') : ''}. <span className="muted">{s.note}</span>
                  </li>
                ))}
              </ul>
            </>
          )}
        </div>
      )}
    </Disclosure>
  )
}
