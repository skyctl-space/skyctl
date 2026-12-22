import { memo, RefObject, useEffect, useState } from 'react'
import { t } from '../i18n'
import { countRender } from './renderCount'
import { kindWord, num } from './skyCard'
import { Problem, searchObjects, SkyObject } from './skyApi'
import { ProblemNote } from './skyCard'

/**
 * The sky search, one implementation for every place that has it: the Sky sheet (solar and planetary screens, and deep sky until the sheet leaves it) and the
 * search on the deep-sky map (`web/src/deepsky/MapSearch.tsx`, docs/project/deep-sky/map-component.md). The pieces are the query's answer (`useSearch`), the
 * field (`SearchBox`) and what the answer looks like (`SearchResults`); where they are laid out is the place's own.
 */

export type Search =
  | { s: 'idle' }
  | { s: 'loading' }
  | { s: 'ok'; q: string; objects: SkyObject[] }
  | { s: 'problem'; problem: Problem }

/** What the search box has asked: debounced, the stale request aborted, a busy pool asked again after its Retry-After. */
export function useSearch(query: string): Search {
  const [state, setState] = useState<Search>({ s: 'idle' })
  useEffect(() => {
    const q = query.trim()
    if (!q) { setState({ s: 'idle' }); return }
    setState((s) => (s.s === 'ok' ? s : { s: 'loading' }))
    const ctl = new AbortController()
    let timer = 0
    const ask = async (tries: number) => {
      const r = await searchObjects(q, ctl.signal)
      if (ctl.signal.aborted) return
      if (r.ok) { setState({ s: 'ok', q, objects: r.value.objects }); return }
      if (r.problem.kind === 'aborted') return
      setState({ s: 'problem', problem: r.problem })
      if (r.problem.kind === 'busy' && tries < 4) timer = window.setTimeout(() => { void ask(tries + 1) }, r.problem.retryS * 1000)
    }
    timer = window.setTimeout(() => { void ask(0) }, 250)
    return () => { ctl.abort(); window.clearTimeout(timer) }
  }, [query])
  return state
}

/** The field: the magnifier, the input (selects its text on focus). `testid` names it for the tests of the place that draws it. */
export function SearchBox({ inputRef, value, onChange, testid, tour, className }: { inputRef: RefObject<HTMLInputElement>; value: string; onChange: (v: string) => void; testid: string; tour?: string; className?: string }) {
  return (
    <div className={className ? `sky-search ${className}` : 'sky-search'} data-tour={tour}>
      <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><circle cx="8.5" cy="8.5" r="5.5" fill="none" stroke="currentColor" strokeWidth="1.8" /><path d="M13 13l4 4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" /></svg>
      <input ref={inputRef} type="search" enterKeyHint="search" autoComplete="off" autoCapitalize="off" spellCheck={false} maxLength={64} value={value} onChange={(e) => onChange(e.target.value)} onFocus={(e) => e.currentTarget.select()} placeholder={t('sky.search_placeholder')} aria-label={t('sky.search_label')} data-testid={testid} />
    </div>
  )
}

/** The search results: rendered again only when the answer changes, not on a status update or a keystroke that has no new answer yet. `onAdd` (the map's quick add) draws a button beside each row. */
const ResultsList = memo(function ResultsList({ objects, onPick, onAdd, testid }: { objects: SkyObject[]; onPick: (id: string) => void; onAdd?: (o: SkyObject) => void; testid: string }) {
  countRender('SkyResults')
  return (
    <ul className="sky-results" data-testid={`${testid}-results`} aria-label={t('sky.results')}>
      {objects.map((o) => (
        <li key={o.id} className={onAdd ? 'sky-result-add' : undefined}>
          <button type="button" className="sky-row" onClick={() => onPick(o.id)} data-testid={`${testid}-result`}>
            <span className="sky-row-name">{o.name}</span>
            <ul className="sky-dots sky-row-meta">{[o.names.find((n) => !o.name.includes(n)) ?? null, kindWord(o.kind), o.mag != null ? t('sky.card.mag', { mag: num(o.mag, 1) }) : null].filter((x): x is string => !!x).map((x) => <li key={x}>{x}</li>)}</ul>
          </button>
          {onAdd && <button type="button" className="sky-result-plus" aria-label={t('sky.result.add', { name: o.name })} title={t('sky.result.add', { name: o.name })} onClick={() => onAdd(o)} data-testid={`${testid}-add`}>{'+'}</button>}
        </li>
      ))}
    </ul>
  )
})

/** What the query's answer says: the rows, "nothing found", the problem, or "searching". */
export function SearchResults({ search, onPick, onAdd, testid = 'sky' }: { search: Search; onPick: (id: string) => void; onAdd?: (o: SkyObject) => void; testid?: string }) {
  if (search.s === 'ok' && search.objects.length) return <ResultsList objects={search.objects} onPick={onPick} onAdd={onAdd} testid={testid} />
  if (search.s === 'ok') return <div className="sky-empty" role="status" data-testid={`${testid}-none`}><b>{t('sky.none.title', { text: search.q })}</b><p>{t('sky.none.text')}</p></div>
  if (search.s === 'problem') return <ProblemNote p={search.problem} />
  return <p className="hint-text sky-empty" role="status">{t('sky.searching')}</p>
}
