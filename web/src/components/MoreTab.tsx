import { ReactNode, useEffect, useState } from 'react'
import { t } from '../i18n'
import { GONE_FROM_MORE, MOVED_TO_SETTINGS } from '../boxsettings/moved'
import { Status } from '../api'
import { openSettings } from '../boxsettings/route'
import { Disclosure, ErrorLine, useAction } from './ui'
import { Stacking, stackSummary, useStackInfo } from './Stacking'
import { SequenceSettings } from './SequenceSettings'
import { EclipseSettings } from './EclipseSettings'
import { useSetting } from '../settings'
import { OpticalSetupPicker } from './OpticalSetups'
import { SamplingReport } from './SamplingReport'
import { PlateSolveSettings } from './PlateSolveSettings'
import { differs, MeasuredScale } from './MeasuredScale'

/** The optical setup: one dropdown, one Manage button, one line of what is in use (the form lives in the Manage dialog). */
function OpticsSettings({ status, openOptics, opticsOpen }: { status: Status | null; openOptics: () => void; opticsOpen: boolean }) {
  const o = status?.optics
  const { err } = useAction()
  if (!o) return null
  const sun = status?.sun
  const mismatch = sun && o.expected_radius_px && Math.abs(sun.radius / o.expected_radius_px - 1) > 0.1
  return (
    <div>
      <OpticalSetupPicker status={status} openManager={openOptics} modalOpen={opticsOpen} />
      {!o.expected_radius_px && <p className="hint-text">{t('moretab.choose_or_create_an_optical')}</p>}
      <MeasuredScale status={status} />
      <SamplingReport status={status} />
      {mismatch && <div className="warn">{t('moretab.measured_radius_radius_px_differs', { radius: sun!.radius.toFixed(0), expected_radius_px: o.expected_radius_px!.toFixed(0) })}</div>}
      <ErrorLine error={err} />
    </div>
  )
}

/** Rows only, one collapsed line each: this session first, then Setup (set once). Box-level settings are in the Settings gear (ADR 0056). */
export function MoreTab({ status, focus, openFiles, openOptics, opticsOpen }: { status: Status | null; focus: { id: string; nonce: number } | null; openFiles: (path?: string) => void; openOptics: () => void; opticsOpen: boolean }) {
  const [saved, setSaved] = useSetting('ui.more_open', '')
  // a row that moved to Settings (or went) is dropped silently from a remembered id: More must never open Settings by itself at load
  const norm = (id: string | null | undefined) => (id == null || id in MOVED_TO_SETTINGS || GONE_FROM_MORE.includes(id) ? null : id)
  const [open, setOpenRaw] = useState<string | null>(norm(focus?.id) ?? norm(saved))
  const setOpen = (v: string | null | ((cur: string | null) => string | null)) => setOpenRaw((cur) => norm(typeof v === 'function' ? v(cur) : v))
  useEffect(() => { if (focus) setOpen(focus.id) }, [focus?.nonce]) // eslint-disable-line react-hooks/exhaustive-deps
  const [stackInfo, reloadStack] = useStackInfo()
  const o = status?.optics
  const sun = status?.sun
  const mismatch = !!(sun && o?.expected_radius_px && Math.abs(sun.radius / o.expected_radius_px - 1) > 0.1)
  const item = (id: string, title: string, summary: string, body: ReactNode) => (
    <Disclosure key={id} tour={`more-${id}`} title={title} summary={summary} open={open === id} onToggle={(isOpen) => { setOpen((cur) => (isOpen ? id : cur === id ? null : cur)); if (isOpen) setSaved(id); else if (open === id) setSaved('') }}>{open === id ? body : null}</Disclosure>
  )
  return (
    <>
      <h2 className="more-group">{t('moretab.this_session')}</h2>
      {item('eclipse', t('moretab.eclipse'), `${status?.eclipse_settings?.mode ?? 'auto'}${status?.eclipse ? t('moretab.eclipse_now') : ''}${status?.eclipse_settings?.trace_running ? t('moretab.tracing') : ''}`, <EclipseSettings status={status} />)}
      {item('sequences', t('moretab.sequences'), status?.capture.auto_resume ? `resume by itself: ${status.capture.auto_resume.enabled ? 'on' : 'off'}` : '', <SequenceSettings status={status} />)}
      <h2 className="more-group">{t('moretab.setup_group')}</h2>
      {item('optics', t('moretab.optical_setup'), (o?.setup?.active ? `${o.setup.active}${o.setup.modified ? ' (modified)' : ''} · ` : '') + (o && differs(o) ? t('moretab.size_check_suggests_suggested_multiplier', { suggested_multiplier: o.suggested_multiplier!.toFixed(2), focal_multiplier: o.focal_multiplier }) : mismatch ? t('moretab.check_radius') : o?.focal_length_mm ? `${o.focal_multiplier !== 1 ? t('moretab.focal_with_multiplier', { effective: Math.round(o.focal_length_mm * o.focal_multiplier), focal: o.focal_length_mm, multiplier: o.focal_multiplier }) : `${o.focal_length_mm} mm`}${o.scale_arcsec_per_px ? t('moretab.scale_arcsec_per_px_px', { scale_arcsec_per_px: o.scale_arcsec_per_px.toFixed(2) }) : ''}` : t('moretab.not_set')), <OpticsSettings status={status} openOptics={openOptics} opticsOpen={opticsOpen} />)}
      {item('stacking', t('moretab.stacking'), stackSummary(stackInfo), <Stacking info={stackInfo} status={status} reload={reloadStack} onOpenFiles={() => openFiles('stacks')} />)}
      {item('platesolve', t('moretab.plate_solving'), status?.solver ? (status.solver.download.running ? t('moretab.downloading_value', { value: Math.round(100 * status.solver.download.bytes_done / Math.max(1, status.solver.download.bytes_total)) }) : status.solver.ready ? 'ready' : status.solver.program ? t('moretab.needs_index_files') : t('moretab.solver_not_installed')) : '', <PlateSolveSettings status={status} />)}
      {item('wifi', t('moretab.wifi'), status?.wifi ? (status.wifi.trial ? t('moretab.wifi_summary_trial') : status.wifi.hotspot ? t('moretab.wifi_summary_hotspot') : status.wifi.ssid ? t('moretab.wifi_summary_network', { ssid: status.wifi.ssid }) : t('moretab.wifi_summary_none')) : t('moretab.wifi_summary_unavailable'), (
        <>
          <p className="hint-text">{t('moretab.wifi_body')}</p>
          <div className="btnrow"><button type="button" className="wide" data-testid="more-wifi-open" onClick={() => openSettings('wifi')}>{t('moretab.wifi_open')}</button></div>
        </>
      ))}
      <p className="hint-text more-box-hint" data-testid="more-box-hint">{t('moretab.box_settings_hint')}</p>
    </>
  )
}
