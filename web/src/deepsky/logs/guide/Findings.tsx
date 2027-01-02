import { useState } from 'react'
import { t, tr } from '../../../i18n'
import { timeOf } from '../Story'
import { findingId, FINDINGS_SHOWN, orderFindings, type Finding } from './model'

/** The moment a finding links to, as the person reads it: a time, or a range when it lasted. */
const momentText = (f: Finding): string => (f.to_ms - f.from_ms >= 60_000 ? t('deepsky.ga_log.f_show_range', { from: timeOf(f.from_ms), to: timeOf(f.to_ms) }) : t('deepsky.ga_log.f_show', { time: timeOf(f.from_ms) }))

/**
 * What happened here (visual mockup 06-what-happened, frame 1): the findings of the rules, worst first, at most three until the person asks for the
 * rest. Each is ONE sentence from the server (a key and named parameters, so it translates), its evidence, what to do, and a link that shows its
 * moment. A finding is advice: nothing here changes a setting. The shape says the tone too (▲ Warn, ● Info), never the colour alone.
 */
export function Findings({ list, selected, show, loading }: { list: Finding[] | null; selected: string | null; show: (f: Finding) => void; loading: boolean }) {
  const [all, setAll] = useState(false)
  // one finding is read in full at a time (the first, or the one that was opened with Show); the others are a line each, so three fit the column
  const [read, setRead] = useState<string | null>(null)
  if (!list) return loading ? <p className="hint-text" role="status">{t('deepsky.ga_log.loading')}</p> : null
  const ordered = orderFindings(list)
  // a finding that was opened stays on the list whatever its place
  const shown = all ? ordered : ordered.filter((f, i) => i < FINDINGS_SHOWN || findingId(f) === selected)
  const more = ordered.length - shown.length
  const open = read ?? selected ?? (shown[0] ? findingId(shown[0]) : null)
  if (!ordered.length) return <p className="hint-text" data-testid="ga-found-empty">{t('deepsky.ga_log.found_empty')}</p>
  return (
    <>
      <ul className="gx-fnd" data-testid="ga-findings" data-count={ordered.length}>
        {shown.map((f) => (
          <li key={findingId(f)} data-testid="ga-finding" data-rule={f.rule} data-severity={f.severity} data-selected={findingId(f) === selected} data-open={findingId(f) === open}>
            <button type="button" className="gx-ft" data-testid="ga-finding-head" aria-expanded={findingId(f) === open} onClick={() => setRead(findingId(f) === open ? '' : findingId(f))}>
              <span className="gx-fi" aria-hidden="true">{f.severity === 'warn' ? '▲' : '●'}</span>
              <span className="sr-only">{t(f.severity === 'warn' ? 'deepsky.ga_log.f_warn' : 'deepsky.ga_log.f_info')}: </span>
              <span data-testid="ga-finding-text">{tr(f.key, f.params, f.text)}</span>
            </button>
            {findingId(f) === open && <>
              <p data-testid="ga-finding-evidence">{tr(f.evidence_key, f.params, f.evidence_text)}</p>
              <p><b>{t('deepsky.ga_log.f_what_to_do')}</b> {tr(f.action_key, f.params, f.action_text)}</p>
            </>}
            <button type="button" className="linklike gx-show" data-testid="ga-finding-show" aria-pressed={findingId(f) === selected} onClick={() => { setRead(findingId(f)); show(f) }}>{momentText(f)}</button>
          </li>
        ))}
      </ul>
      {(more > 0 || (all && ordered.length > FINDINGS_SHOWN)) && (
        <button type="button" className="quiet small gx-found-more" data-testid="ga-found-more" onClick={() => setAll(!all)}>
          {all ? t('deepsky.ga_log.f_fewer') : t('deepsky.ga_log.f_more', { count: more })}
        </button>
      )}
    </>
  )
}
