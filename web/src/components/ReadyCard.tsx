import { ReactNode } from 'react'
import { Status } from '../api'
import { gb, StorageData } from './Storage'
import { useLibrary } from './CalibrationModal'
import { t } from '../i18n'

type Tone = 'ok' | 'warn' | 'idle'
interface Check { id: string; label: string; state: string; tone: Tone }

/**
 * "Ready to record?": one line per thing that is set once, each a state in words and a tap to its row. Warnings that used to live only
 * inside a row (FAT32, USB 3, no flat, a clock that is not synchronised) show here too.
 */
export function ReadyCard({ status, storage: data, open, extra }: { status: Status | null; storage: StorageData | null; open: (id: string) => void; extra?: ReactNode }) {
  const lib = useLibrary(status)
  const o = status?.optics
  const cur = data?.current
  const checks: Check[] = []

  checks.push(o?.setup?.active
    ? { id: 'optics', label: t('readycard.optical_setup'), state: `${o.setup.active}${o.setup.modified ? ' (modified)' : ''}`, tone: 'ok' }
    : o?.focal_length_mm ? { id: 'optics', label: t('readycard.optical_setup'), state: t('readycard.focal_length_mm_mm_no', { focal_length_mm: o.focal_length_mm }), tone: 'ok' }
    : { id: 'optics', label: t('readycard.optical_setup'), state: t('readycard.not_set'), tone: 'warn' })

  const ntp = status?.clock?.ntp_synchronized
  const clock = ntp === true ? t('readycard.clock_synchronised') : ntp === false ? t('readycard.clock_not_synchronised') : t('readycard.clock_unknown')
  checks.push(status?.site
    ? { id: 'site', label: t('readycard.site_and_clock'), state: t('readycard.site_set_clock', { clock }), tone: ntp === false ? 'warn' : 'ok' }
    : { id: 'site', label: t('readycard.site_and_clock'), state: t('readycard.site_not_set_clock', { clock }), tone: 'warn' })

  if (cur) {
    const bad = cur.problem || cur.max_file_bytes != null
    const why = cur.problem ?? (cur.max_file_bytes != null ? t('readycard.fat32_files_stop_at_4') : '')
    checks.push({ id: 'storage', label: t('readycard.storage'), state: `${cur.label || 'drive'}: ${gb(cur.free)} free${why ? `, ${why}` : ''}`, tone: bad || !cur.available ? 'warn' : 'ok' })
  } else checks.push({ id: 'storage', label: t('readycard.storage'), state: 'reading…', tone: 'idle' })

  if (!status?.camera) checks.push({ id: 'stacking', label: t('readycard.calibration'), state: t('readycard.open_a_camera_to_check'), tone: 'idle' })
  else if (!lib) checks.push({ id: 'stacking', label: t('readycard.calibration'), state: 'reading…', tone: 'idle' })
  else {
    const word = (name: string, p: { file: string | null; match: string } | null) => (!p || !p.file ? t('readycard.no_name', { name }) : p.match === 'exact' ? t('readycard.name_matches', { name }) : t('readycard.name_differs', { name }))
    const d = word('dark', lib.dark), f = word('flat', lib.flat)
    checks.push({ id: 'stacking', label: t('readycard.calibration'), state: `${d}, ${f}`, tone: lib.dark?.file && lib.dark.match === 'exact' && lib.flat?.file && lib.flat.match === 'exact' ? 'ok' : 'warn' })
  }

  const todo = checks.filter((c) => c.tone === 'warn').length
  return (
    <section className="ready-card" aria-label={t('readycard.ready_to_record')} data-tour="more-ready">
      <h2 className="ready-h">{t('readycard.ready_to_record')}{' '}<span className="ready-sum">{todo ? t('readycard.todo_to_look_at', { todo }) : t('readycard.all_set')}</span></h2>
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
