import { useEffect, useState } from 'react'
import { Badge } from '../../../components/Badge'
import { ErrorLine, Segmented, Switch } from '../../../components/ui'
import { Term } from '../../../components/Term'
import { fmtNumber, t } from '../../../i18n'
import { PanelMenu } from '../../../shell/PanelFrame'
import { Folded, rangeText } from './Folded'
import { Dithers } from './Dithers'
import { Findings } from './Findings'
import { OverTime } from './OverTime'
import { Periodic } from './Periodic'
import { Scatter } from './Scatter'
import { findingId, findingZoom, fixed, toUnit, unitOf, type Analysis as A, type Finding, type GEvent, type GStretch, type Ref, type Unit, type View } from './model'
import { useAnalysis } from './useAnalysis'

const textHref = (file: string) => `/api/debug/internal/${file}`

/** The analysis of one stretch, inside Logs (visual mockup 02-over-time): the timeline folded to its Guiding lane, Over time, This stretch, and What happened here. */
export function GuideAnalysis({ sel, setSel, nightStretches, title, onBack }: {
  sel: Ref & { zoom?: [number, number] }; setSel: (r: Ref) => void; nightStretches: { file: string; id: string; s: GStretch }[]; title: string; onBack: () => void
}) {
  const [zoom, setZoom] = useState<[number, number] | null>(sel.zoom ?? null)
  const [leftOut, setLeftOut] = useState(true)
  const [want, setWant] = useState<Unit>('arcsec')
  const [picked, setPicked] = useState<GEvent | null>(null)
  const [view, setView] = useState<View>('time')
  const [dither, setDither] = useState<number | null>(null)
  const [foundId, setFoundId] = useState<string | null>(null)
  const [focus, setFocus] = useState<[number, number] | null>(null)
  const key = `${sel.file}/${sel.id}`
  useEffect(() => { setZoom(sel.zoom ?? null); setPicked(null); setDither(null); setFoundId(null); setFocus(null) }, [key, sel.zoom])
  const { data: got, err } = useAnalysis({ ...sel, from: zoom?.[0] ?? null, to: zoom?.[1] ?? null, settling: leftOut ? 'exclude' : 'include', view })
  const a: A | null = got && got.file === sel.file && got.selection.stretch === sel.id && got.view === view ? got : null
  // while another view is being read, This stretch keeps the last answer of the same stretch and the same settling choice (never one made with the other choice)
  const stale: A | null = got && got.file === sel.file && got.selection.stretch === sel.id && got.settling === (leftOut ? 'exclude' : 'include') ? got : null
  const s = a?.stretches.find((x) => x.id === sel.id) ?? nightStretches.find((x) => x.file === sel.file && x.id === sel.id)?.s ?? null
  const scale = a?.pixel_scale_arcsec ?? s?.pixel_scale_arcsec ?? null
  const unit = unitOf(want, scale)
  const menu = [
    { id: 'ga-text', label: t('deepsky.ga_log.show_text'), go: () => { window.open(textHref(sel.file), '_blank', 'noopener') } },
    { id: 'ga-download', label: t('deepsky.ga_log.download'), go: () => { const l = document.createElement('a'); l.href = textHref(sel.file); l.download = sel.file.split('/').pop() ?? 'guide.log'; l.click() } },
  ]
  const live = !!s?.open
  // the findings are whole-stretch: the last answer of this stretch serves whatever the view, range or settling choice being read
  const shownAnswer = a ?? stale
  const findings: Finding[] | null = shownAnswer ? (shownAnswer.findings ?? []) : null
  // Show: the Over time view zoomed to the moment and outlined, or the Dithers view on the dither (the rows are read with that view)
  const show = (f: Finding) => {
    setFoundId(findingId(f)); setPicked(null)
    if (f.view === 'dithers') { setView('dithers'); setZoom(null); setFocus(null); setDither(f.from_ms) }
    else { setView('time'); setZoom(findingZoom(f)); setFocus([f.from_ms, f.to_ms]); setDither(null) }
  }
  const cols = a?.series?.columns ?? []
  const zoomIn = () => { if (a && cols.length > 3) { const c = cols; const d0 = c[0].t_ms, d1 = c[c.length - 1].t_ms; setZoom([d0 + (d1 - d0) / 4, d1 - (d1 - d0) / 4]) } }
  return (
    <>
      <Folded stretches={nightStretches} sel={sel} pick={setSel} shown={zoom} events={a?.events ?? []} now={Date.now()} title={title}
        tools={<span className="lg-tools"><button type="button" data-testid="ga-back" onClick={onBack}>{t('deepsky.ga_log.back')}</button></span>} />
      <div className="lg-ga" data-testid="ga-screen">
        <section className="lg-card gx-main" aria-label={t('deepsky.ga_log.main_aria')}>
          <header className="lg-head gx-head">
            <h3 data-testid="ga-title">{s ? rangeText(s) : ''}</h3>
            {live && <Badge tone="run" data-testid="ga-live">{t('deepsky.ga_log.live')}</Badge>}
            <span className="lg-tools">
              <Segmented label={t('deepsky.ga_log.view')} value={view} onChange={setView} options={[
                { id: 'time', label: t('deepsky.ga_log.view_time') }, { id: 'scatter', label: t('deepsky.ga_log.view_scatter') }, { id: 'periodic', label: t('deepsky.ga_log.view_periodic') }, { id: 'dithers', label: t('deepsky.ga_log.view_dithers') },
              ]} />
              <Segmented label={t('deepsky.ga_log.unit')} value={unit} onChange={setWant} options={[
                { id: 'arcsec', label: t('deepsky.ga_log.unit_arcsec'), off: scale ? null : t('deepsky.ga_log.unit_off') },
                { id: 'px', label: t('deepsky.ga_log.unit_px') },
              ]} />
              <PanelMenu title={t('deepsky.ga_log.main_aria')} items={menu} />
            </span>
          </header>
          <div className="lg-body gx-body" data-scrolls="">
            <ErrorLine error={err} />
            <Legend view={view} leftOut={leftOut} />
            {a ? (view === 'scatter' ? <Scatter a={a} unit={unit} />
              : view === 'periodic' ? <Periodic a={a} unit={unit} />
              : view === 'dithers' ? <Dithers a={a} unit={unit} picked={dither} pick={setDither} />
              : <OverTime a={a} unit={unit} picked={picked} pick={setPicked} zoom={(from, to) => setZoom([from, to])} canZoomIn={cols.length > 3} focus={focus} />)
              : !err && <p className="hint-text" role="status" data-testid="ga-loading">{t('deepsky.ga_log.loading')}</p>}
            {(view === 'time' || zoom) && (
              <div className="btnrow">
                {view === 'time' && <button type="button" className="quiet small" data-testid="ga-zoom-in" disabled={!a || cols.length < 4} onClick={zoomIn}>{t('deepsky.ga_log.zoom_in')}</button>}
                {zoom && <button type="button" className="quiet small" data-testid="ga-zoom-reset" onClick={() => { setZoom(null); setFocus(null) }}>{t('deepsky.ga_log.zoom_reset')}</button>}
              </div>
            )}
          </div>
        </section>
        <div className="gx-right">
          <section className="lg-card gx-this" data-testid="ga-this" aria-label={t('deepsky.ga_log.this_stretch')}>
            <header className="lg-head"><h3>{t(zoom ? 'deepsky.ga_log.shown' : 'deepsky.ga_log.this_stretch')} <Term id="guide-stretch"><></></Term></h3>{live && <Badge tone="run">{t('deepsky.ga_log.live')}</Badge>}</header>
            <div className="lg-body" data-scrolls="">{(a ?? stale) ? <ThisStretch a={(a ?? stale)!} unit={unit} leftOut={leftOut} setLeftOut={setLeftOut} /> : null}</div>
          </section>
          <section className="lg-card gx-found" data-testid="ga-found" aria-label={t('deepsky.ga_log.found_title')}>
            <header className="lg-head"><h3>{t('deepsky.ga_log.found_title')} <Term id="guide-finding"><></></Term></h3></header>
            <div className="lg-body" data-scrolls=""><Findings list={findings} selected={foundId} show={show} loading={!err} /></div>
          </section>
        </div>
      </div>
    </>
  )
}

/** What the colours and marks of the plot below mean: the same words for the three views where they apply. */
function Legend({ view, leftOut }: { view: View; leftOut: boolean }) {
  const shade = <span className="k shade">{t(leftOut ? 'deepsky.ga_log.leg_settle_out' : 'deepsky.ga_log.leg_settle_in')}</span>
  return (
    <div className="gx-legend" aria-hidden="true" data-view={view}>
      {view === 'periodic' && <span className="k ra">{t('deepsky.ga_log.leg_ra')}</span>}
      {view !== 'dithers' && view !== 'periodic' && <><span className="k ra">{t('deepsky.ga_log.leg_ra')}</span><span className="k dec">{t('deepsky.ga_log.leg_dec')}</span></>}
      {view === 'time' && <><span>◇ {t('deepsky.ga_log.leg_dither')}</span>{shade}<span>⊕ {t('deepsky.ga_log.leg_cal')}</span><span>⇄ {t('deepsky.ga_log.leg_flip')}</span><span className="lost">▲ {t('deepsky.ga_log.leg_lost')}</span></>}
      {view === 'scatter' && <span className="k ell">{t('deepsky.ga_log.sc_leg_ellipse')}</span>}
      {view === 'dithers' && <><span className="k ok">{t('deepsky.ga_log.dt_leg_ok')}</span><span className="k bad lost">▲ {t('deepsky.ga_log.dt_leg_bad')}</span></>}
    </div>
  )
}

function ThisStretch({ a, unit, leftOut, setLeftOut }: { a: A; unit: Unit; leftOut: boolean; setLeftOut: (v: boolean) => void }) {
  const sm = a.summary
  const scale = a.pixel_scale_arcsec
  const rms = (unit === 'arcsec' ? sm.rms_arcsec : sm.rms_px)
  const num = (px: number) => fixed(toUnit(px, scale, unit))
  const big = (v: string) => t(unit === 'arcsec' ? 'deepsky.ga_log.big_arcsec' : 'deepsky.ga_log.big_px', { value: v })
  return (
    <>
      <div className="gx-big" data-testid="ga-rms">
        {rms ? <><b data-testid="ga-rms-total">{big(fixed(rms.total))}</b><span data-testid="ga-rms-line">{t('deepsky.ga_log.rms_line', { ra: fixed(rms.ra), dec: fixed(rms.dec) })}</span></> : <span>{t('deepsky.ga_log.no_rms')}</span>}
      </div>
      <dl className="gx-kv">
        {sm.peak && <><dt>{t('deepsky.ga_log.peak')}</dt><dd data-testid="ga-peak">{t(unit === 'arcsec' ? 'deepsky.ga_log.peak_arcsec' : 'deepsky.ga_log.peak_px', { ra: num(Math.abs(sm.peak.ra_px)), dec: num(Math.abs(sm.peak.dec_px)) })}</dd></>}
        <dt>{t('deepsky.ga_log.frames')}</dt><dd data-testid="ga-frames">{t('deepsky.ga_log.frames_value', { frames: fmtNumber(sm.frames, { useGrouping: true }), lost: sm.lost })}</dd>
        <dt>{t('deepsky.ga_log.dithers')}</dt><dd data-testid="ga-dithers">{sm.dithers > 0 ? t('deepsky.ga_log.dithers_value', { count: sm.dithers }) : t('deepsky.ga_log.dithers_none')}</dd>
        {sm.snr_mean != null && <><dt>{t('deepsky.ga_log.star')}</dt><dd data-testid="ga-star">{t('deepsky.ga_log.star_value', { snr: Math.round(sm.snr_mean) })}</dd></>}
      </dl>
      <Switch checked={leftOut} onChange={setLeftOut} label={t('deepsky.ga_log.leave_out')} />
      <p className="hint-text" data-testid="ga-settle-note"><Term id="settling"><></></Term>{' '}
        {!leftOut ? t('deepsky.ga_log.settle_counted') : sm.settling_frames > 0 ? t('deepsky.ga_log.settle_left_out', { count: sm.settling_frames }) : t('deepsky.ga_log.settle_none')}
      </p>
    </>
  )
}
