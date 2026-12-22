import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { Status } from '../api'
import { t } from '../i18n'
import { PickContext } from '../sky/pick'
import { skyHeld } from '../sky/held'
import { readRecents, kindWord } from '../sky/skyCard'
import { registerSearchFocus } from '../sky/searchFocus'
import type { SkyObject } from '../sky/skyApi'
import { SearchBox, SearchResults, useSearch } from '../sky/SkySearch'
import { ListsPane } from '../sky/SkyLists'
import { TonightList } from '../sky/SkyTonight'
import { SolarList } from '../sky/SkySolar'
import { startPlans, undoUse, useObject, type Done } from './plan/api'

type Chip = 'tonight' | 'solar' | 'recent' | 'lists'
const CHIPS: Chip[] = ['tonight', 'solar', 'recent', 'lists']
const label = (c: Chip) => (c === 'tonight' ? t('sky.chip.tonight_best') : c === 'solar' ? t('sky.solar.tab') : c === 'recent' ? t('sky.lists.tab_recent') : t('sky.lists.tab_lists'))
const ACK_MS = 10_000

/**
 * The sky search on the deep-sky map (`ds.framing`, docs/project/deep-sky/map-component.md): a field at the top left of the map, chips under it, and a list that
 * floats over the map and scrolls inside itself (the map is never resized, ADR 0022). `/` focuses the field and Escape closes the list. A pick only SELECTS
 * the object (the workspace's shared selection, which the map and the cards read); looking never changes the plan or moves the mount. The quick + is
 * *Add to plan*, the same request as the card's button, with the same Undo for 10 seconds; it is not drawn on a phone (read only).
 */
export function MapSearch({ status, phone, select, picker }: { status: Status | null; phone: boolean; select: (id: string) => void; picker?: boolean }) {
  const [query, setQuery] = useState('')
  const [chip, setChip] = useState<Chip | null>(null)
  const [recents, setRecents] = useState(readRecents)
  const search = useSearch(query)
  const input = useRef<HTMLInputElement>(null)
  const root = useRef<HTMLDivElement>(null)
  const typing = query.trim().length > 0
  const open = typing || chip !== null
  const [ack, setAck] = useState<{ done: Done } | { error: string } | null>(null)
  const [busy, setBusy] = useState(false)
  const held = skyHeld(status)

  const close = useCallback(() => { setQuery(''); setChip(null) }, [])
  const pick = useCallback((id: string) => { close(); select(id); input.current?.blur() }, [close, select])
  useEffect(() => registerSearchFocus(() => { input.current?.focus({ preventScroll: true }); input.current?.select() }), [])
  useEffect(() => { if (!phone && !picker) startPlans() }, [phone, picker])
  useEffect(() => { if (chip === 'recent') setRecents(readRecents()) }, [chip])

  // `/` focuses the field when no text field has focus; Escape closes the list (not while Settings or the tour is in front)
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      const a = document.activeElement
      const typingElsewhere = a instanceof HTMLElement && a !== input.current && (a.tagName === 'INPUT' || a.tagName === 'TEXTAREA' || a.tagName === 'SELECT' || a.isContentEditable)
      if (e.key === '/' && !e.ctrlKey && !e.metaKey && !e.altKey && a !== input.current && !typingElsewhere) {
        e.preventDefault(); input.current?.focus({ preventScroll: true })
      } else if (e.key === 'Escape' && open && !document.querySelector('.tour, .settings-back, .term-bubble')) {
        e.preventDefault(); close()
        if (a === input.current) input.current?.blur()
      }
    }
    document.addEventListener('keydown', k)
    return () => document.removeEventListener('keydown', k)
  }, [open, close])

  // the acknowledgement of a quick add goes by itself after 10 seconds
  useEffect(() => {
    if (!ack) return
    const h = window.setTimeout(() => setAck(null), ACK_MS)
    return () => window.clearTimeout(h)
  }, [ack])
  const add = useCallback(async (o: SkyObject) => {
    setBusy(true); setAck(null)
    const r = await useObject(o.id, o.name, 'add')
    setBusy(false)
    setAck(r.ok ? { done: r } : { error: r.problem.text })
  }, [])
  const undo = async () => {
    if (!ack || !('done' in ack)) return
    setBusy(true)
    const e = await undoUse(ack.done)
    setBusy(false)
    setAck(e ? { error: e.text } : null)
  }
  const pickCtx = useMemo(() => pick, [pick])

  return (
    <div className="ds-search" ref={root} data-testid="ds-map-search" data-open={open ? '' : undefined}>
      <SearchBox inputRef={input} value={query} onChange={setQuery} testid="ds-search-input" />
      <div className="ds-search-chips" role="group" aria-label={t('sky.lists.tabs')}>
        {CHIPS.map((c) => (
          <button key={c} type="button" className={`ds-chip${chip === c ? ' on' : ''}`} aria-pressed={chip === c} data-testid={`ds-chip-${c}`} onClick={() => { setQuery(''); setChip(chip === c ? null : c) }}>{label(c)}</button>
        ))}
        {held && <span className="ds-chip-note" role="status" data-testid="ds-search-waits">{t('sky.map.waits_chip')}</span>}
      </div>
      {open && (
        <div className="ds-search-pop" data-testid="ds-search-pop">
          <PickContextProvider value={pickCtx}>
            {typing ? <SearchResults search={search} onPick={pick} onAdd={phone || picker ? undefined : (o) => { if (!busy) void add(o) }} testid="ds-search" />
              : chip === 'tonight' ? <TonightList tz={status?.server_tz?.name} />
                : chip === 'solar' ? <SolarList status={status} />
                : chip === 'lists' ? <ListsPane />
                  : recents.length > 0 ? (
                    <ul className="sky-results" data-testid="ds-search-recents">
                      {recents.map((r) => <li key={r.id}><button type="button" className="sky-row" onClick={() => pick(r.id)} data-testid="ds-search-recent"><span className="sky-row-name">{r.name}</span><ul className="sky-dots sky-row-meta"><li>{kindWord(r.kind)}</li></ul></button></li>)}
                    </ul>
                  ) : <p className="hint-text sky-empty" data-testid="ds-search-no-recents">{t('sky.hint')}</p>}
          </PickContextProvider>
        </div>
      )}
      {ack && (
        <div className="ds-search-toast" role="status" data-testid="ds-search-ack">
          <span>{'done' in ack ? t('plan.ack_add', { name: ack.done.name, plan: ack.done.planName }) : ack.error}</span>
          {'done' in ack && <button type="button" data-testid="ds-search-undo" disabled={busy} onClick={() => void undo()}>{t('plan.undo')}</button>}
        </div>
      )}
    </div>
  )
}

const PickContextProvider = PickContext.Provider
