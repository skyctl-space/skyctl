import { ReactNode } from 'react'
import { Status } from '../api'
import { useLibrary } from './CalibrationModal'
import { t } from '../i18n'

type Tone = 'ok' | 'idle'
interface Check { id: string; label: string; state: string; tone: Tone }

/**
 * A neutral read-out of what is set: one line per thing, each a state in words and a tap to its row. It reports and never warns: no
 * order, no "not set" alarm (owner's decision of 2026-12-14). Site and Storage live in Settings.
 */
export function ReadyCard({ status, open, extra }: { status: Status | null; open: (id: string) => void; extra?: ReactNode }) {
  const lib = useLibrary(status)
  const o = status?.optics
  const checks: Check[] = []

  checks.push(o?.setup?.active
    ? { id: 'optics', label: t('readycard.optical_setup'), state: `${o.setup.active}${o.setup.modified ? ' (modified)' : ''}`, tone: 'ok' }
    : o?.focal_length_mm ? { id: 'optics', label: t('readycard.optical_setup'), state: t('readycard.focal_length_mm_mm_no', { focal_length_mm: o.focal_length_mm }), tone: 'ok' }
    : { id: 'optics', label: t('readycard.optical_setup'), state: t('readycard.not_set'), tone: 'idle' })

  if (!status?.camera) checks.push({ id: 'stacking', label: t('readycard.calibration'), state: t('readycard.open_a_camera_to_check'), tone: 'idle' })
  else if (!lib) checks.push({ id: 'stacking', label: t('readycard.calibration'), state: 'reading…', tone: 'idle' })
  else {
    const word = (name: string, p: { file: string | null; match: string } | null) => (!p || !p.file ? t('readycard.no_name', { name }) : p.match === 'exact' ? t('readycard.name_matches', { name }) : t('readycard.name_differs', { name }))
    const d = word('dark', lib.dark), f = word('flat', lib.flat)
    checks.push({ id: 'stacking', label: t('readycard.calibration'), state: `${d}, ${f}`, tone: lib.dark?.file && lib.dark.match === 'exact' && lib.flat?.file && lib.flat.match === 'exact' ? 'ok' : 'idle' })
  }

  return (
    <section className="ready-card" aria-label={t('readycard.ready_to_record')} data-tour="more-ready">
      <h2 className="ready-h">{t('readycard.ready_to_record')}</h2>
      <ul className="ready-list">
        {checks.map((c) => (
          <li key={c.id}>
            <button type="button" className={t('readycard.ready_row_tone', { tone: c.tone })} onClick={() => open(c.id)} aria-label={t('readycard.label_state_opens_it', { label: c.label, state: c.state })}>
              <span className="ready-dot" aria-hidden="true" />
              <span className="ready-label">{c.label}</span>
              <span className="ready-state">{c.state}</span>
            </button>
          </li>
        ))}
      </ul>
      {extra}
    </section>
  )
}
