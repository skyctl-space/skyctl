import { ReactNode, useCallback, useEffect, useRef, useState } from 'react'
import { t } from '../i18n'
import { Status } from '../api'
import { profileOf } from '../profile'
import { TonightList } from './SkyTonight'
import { SolarList, defaultTab, tabOrder, SolarTab } from './SkySolar'
import { usePick } from './pick'
import { createList, deleteList, getList, listLists, listObjects, ListDoc, ListSummary, removeObject, addObject, saveList, StoreProblem, UserObject, Damaged } from './listsApi'
import { problemText, refLabel } from './listsText'
import { ObjectForm } from './ObjectForm'
import './lists.css'

/**
 * The Lists part of the Sky sheet (milestone I7): the home of the sheet has two tabs, what you searched before and your lists. A list is ordered and its
 * rows open the object's CARD: a row never moves the mount (R5), the Go to and its confirmation are the card's. Every change names the revision it read;
 * a clash says "changed elsewhere" and asks (Reload, or Keep mine), it never overwrites quietly.
 */
type Tab = SolarTab
// `tab` stays null until the person picks one: until then the profile chooses (the bodies for the Sun, the Moon and the planets), and it follows a change of profile
let kept: { tab: Tab | null; list: string | null } = { tab: null, list: null }

interface Toast { text: string; undo?: () => Promise<void> }

/** The lists with their toast (and its Undo, 10 s): the Lists tab of the sheet and the "My lists" chip of the map's search draw this one. */
export function ListsPane() {
  const [list, setList] = useState<string | null>(kept.list)
  const [toast, setToast] = useState<Toast | null>(null)
  const timer = useRef(0)
  const [epoch, setEpoch] = useState(0)
  useEffect(() => { kept = { ...kept, list } }, [list])
  useEffect(() => () => window.clearTimeout(timer.current), [])
  const notify = useCallback((tt: Toast | null) => {
    window.clearTimeout(timer.current); setToast(tt)
    if (tt) timer.current = window.setTimeout(() => setToast(null), 10000)
  }, [])
  const undo = async () => { const u = toast?.undo; setToast(null); if (u) { await u(); setEpoch((e) => e + 1) } }
  return (
    <>
      <Lists key={epoch} list={list} setList={setList} notify={notify} />
      <div className="sky-toast-slot" aria-live="polite">
        {toast && <div className="sky-toast" role="status" data-testid="sky-toast"><span>{toast.text}</span>{toast.undo && <button type="button" onClick={() => { void undo() }} data-testid="sky-undo">{t('sky.lists.undo')}</button>}</div>}
      </div>
    </>
  )
}

export function SkyHome({ recent, status }: { recent: ReactNode; status: Status | null }) {
  const profile = profileOf(status)
  const [chosen, setTab] = useState<Tab | null>(kept.tab)
  const tab = chosen ?? defaultTab(profile)
  useEffect(() => { kept = { ...kept, tab: chosen } }, [chosen])
  return (
    <div className="sky-home" data-testid="sky-home">
      <div className="seg sky-tabs" role="tablist" aria-label={t('sky.lists.tabs')}>
        {tabOrder(profile).map((k) => (
          <button key={k} type="button" role="tab" aria-selected={tab === k} className={tab === k ? 'on' : ''} onClick={() => setTab(k)} data-testid={`sky-tab-${k}`} data-tour={k === 'lists' ? 'sky-lists' : undefined}>{k === 'tonight' ? t('sky.tonight.tab') : k === 'recent' ? t('sky.lists.tab_recent') : k === 'lists' ? t('sky.lists.tab_lists') : t('sky.solar.tab')}</button>
        ))}
      </div>
      {tab === 'tonight' ? <TonightList tz={status?.server_tz?.name} /> : tab === 'solar' ? <SolarList status={status} coming /> : tab === 'recent' ? recent : <ListsPane />}
    </div>
  )
}

function Damage({ d }: { d: Damaged[] }) {
  return d.length ? <p className="hint-text sky-damaged" data-testid="sky-damaged">{t('sky.lists.damaged')}</p> : null
}

type Load<T> = { s: 'loading' } | { s: 'ok'; v: T } | { s: 'problem'; p: StoreProblem }

function Lists({ list, setList, notify }: { list: string | null; setList: (id: string | null) => void; notify: (t: Toast | null) => void }) {
  const [form, setForm] = useState(false)
  const pick = usePick()
  if (form) return <ObjectForm onCancel={() => setForm(false)} onSaved={(o) => { setForm(false); notify({ text: t('sky.obj.saved', { name: o.name }) }); pick(o.id) }} />
  if (list) return <ListView id={list} back={() => setList(null)} notify={notify} />
  return <Index open={setList} notify={notify} newObject={() => setForm(true)} />
}

function Index({ open, notify, newObject }: { open: (id: string) => void; notify: (t: Toast | null) => void; newObject: () => void }) {
  const pick = usePick()
  const [lists, setLists] = useState<Load<{ lists: ListSummary[]; max: number; damaged: Damaged[] }>>({ s: 'loading' })
  const [own, setOwn] = useState<UserObject[]>([])
  const [creating, setCreating] = useState(false)
  const [name, setName] = useState('')
  const [err, setErr] = useState<string | null>(null)
  const load = useCallback(async () => {
    const [a, b] = await Promise.all([listLists(), listObjects()])
    setLists(a.ok ? { s: 'ok', v: a.value } : { s: 'problem', p: a.problem })
    if (b.ok) setOwn(b.value.objects)
  }, [])
  useEffect(() => { void load() }, [load])

  const create = async () => {
    const n = name.trim()
    if (!n) return
    setErr(null)
    const r = await createList({ name: n, items: [] })
    if (!r.ok) { setErr(problemText(r.problem)); return }
    setCreating(false); setName(''); open(r.value.id)
  }
  const dropObject = async (o: UserObject) => {
    const r = await removeObject(o.id)
    if (!r.ok) { setErr(problemText(r.problem)); return }
    void load()
    notify({
      text: t('sky.obj.deleted', { name: o.name }),
      undo: async () => {
        const back = await addObject({ ...o, origin: o.origin ?? 'typed' } as never)
        if (!back.ok) setErr(problemText(back.problem))
        void load()
      },
    })
  }

  if (lists.s === 'loading') return <p className="hint-text sky-empty" role="status">{t('sky.loading')}</p>
  if (lists.s === 'problem') return <><p className="err" role="alert">{problemText(lists.p)}</p><div className="btnrow"><button type="button" onClick={() => { setLists({ s: 'loading' }); void load() }}>{t('sky.lists.retry')}</button></div></>
  const all = lists.v.lists
  return (
    <div className="sky-lists" data-testid="sky-lists">
      <Damage d={lists.v.damaged} />
      <h3 className="sky-h">{t('sky.lists.mine')}</h3>
      {all.length === 0 && !creating && <div className="sky-empty" data-testid="sky-lists-empty"><b>{t('sky.lists.empty_title')}</b><p>{t('sky.lists.empty_text')}</p></div>}
      <ul className="sky-results">
        {all.map((l) => (
          <li key={l.id}><button type="button" className="sky-row sky-listrow" onClick={() => open(l.id)} data-testid="sky-list-row"><span className="sky-row-name">{l.name}</span><span className="sky-row-meta">{t('sky.lists.count', { count: l.count })}</span></button></li>
        ))}
      </ul>
      {creating ? (
        <form className="sky-newlist" onSubmit={(e) => { e.preventDefault(); void create() }}>
          <input value={name} maxLength={120} autoFocus autoComplete="off" aria-label={t('sky.lists.new_name')} placeholder={t('sky.lists.new_placeholder')} onChange={(e) => setName(e.target.value)} data-testid="sky-newlist-name" />
          <button type="submit" className="primary" aria-disabled={!name.trim()} data-testid="sky-newlist-create">{t('sky.lists.create')}</button>
          <button type="button" onClick={() => { setCreating(false); setName('') }}>{t('sky.lists.cancel')}</button>
        </form>
      ) : <div className="btnrow"><button type="button" className="grow" onClick={() => setCreating(true)} data-testid="sky-newlist">{t('sky.lists.new')}</button></div>}
      {err && <p className="err" role="alert" data-testid="sky-lists-err">{err}</p>}
      <h3 className="sky-h">{t('sky.obj.mine')}</h3>
      {own.length === 0 && <p className="hint-text">{t('sky.obj.none')}</p>}
      <ul className="sky-results">
        {own.map((o) => (
          <li key={o.id} className="sky-ownrow">
            <button type="button" className="sky-row" onClick={() => pick(o.id)} data-testid="sky-own-row"><span className="sky-row-name">{o.name}</span><span className="sky-row-meta">{t('sky.own.mark')}</span></button>
            <button type="button" className="sky-iconbtn" aria-label={t('sky.obj.delete_named', { name: o.name })} onClick={() => { void dropObject(o) }} data-testid="sky-own-delete"><Cross /></button>
          </li>
        ))}
      </ul>
      <div className="btnrow"><button type="button" className="grow" onClick={newObject} data-testid="sky-newobject">{t('sky.obj.new')}</button></div>
    </div>
  )
}

const Cross = () => <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3 3l10 10M13 3L3 13" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg>
const Arrow = ({ up }: { up: boolean }) => <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d={up ? 'M3 10l5-5 5 5' : 'M3 6l5 5 5-5'} fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>
const Pen = () => <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3 13l1-4 7-7 3 3-7 7-4 1z" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" /></svg>

function ListView({ id, back, notify }: { id: string; back: () => void; notify: (t: Toast | null) => void }) {
  const pick = usePick()
  const [doc, setDoc] = useState<ListDoc | null>(null)
  const [own, setOwn] = useState<UserObject[]>([])
  const [problem, setProblem] = useState<StoreProblem | null>(null)
  const [conflict, setConflict] = useState<{ current: ListDoc | null } | null>(null)
  const [saving, setSaving] = useState(false)
  const [renaming, setRenaming] = useState<string | null>(null)
  const [noting, setNoting] = useState<{ i: number; text: string } | null>(null)
  const [confirmDel, setConfirmDel] = useState(false)
  const cur = useRef<ListDoc | null>(null) // what the person sees (the revision is the server's, below)
  const rev = useRef(0)
  const dirty = useRef(false)
  const running = useRef(false)
  const locked = useRef(false)
  const gone = useRef(false)
  useEffect(() => () => { gone.current = true }, [])

  const adopt = (d: ListDoc) => { cur.current = d; rev.current = d.rev; setDoc(d) }
  const reload = useCallback(async (keepProblem = false) => {
    locked.current = false; dirty.current = false; setConflict(null)
    const [a, b] = await Promise.all([getList(id), listObjects()])
    if (gone.current) return
    if (b.ok) setOwn(b.value.objects)
    if (a.ok) { adopt(a.value); if (!keepProblem) setProblem(null) } else setProblem(a.problem)
  }, [id])
  useEffect(() => { void reload() }, [reload])

  const flush = async () => {
    if (running.current) return
    running.current = true
    let tries = 0
    while (dirty.current && !locked.current && cur.current) {
      dirty.current = false
      setSaving(true)
      const r = await saveList(cur.current, rev.current)
      if (gone.current) break
      if (r.ok) { rev.current = r.value.rev; setProblem(null); tries = 0 }
      else if (r.problem.kind === 'conflict') { locked.current = true; dirty.current = true; setConflict({ current: r.problem.current }) }
      else if (r.problem.kind === 'busy' && tries < 3) { tries++; dirty.current = true; await new Promise((ok) => window.setTimeout(ok, r.problem.kind === 'busy' ? r.problem.retryS * 1000 : 1000)) }
      else { setProblem(r.problem); void reload(true) }
    }
    running.current = false
    if (!gone.current) setSaving(false)
  }
  const change = (fn: (d: ListDoc) => ListDoc) => {
    if (!cur.current || locked.current) return
    const next = fn(cur.current)
    cur.current = next; setDoc(next); dirty.current = true
    void flush()
  }

  const keepMine = async () => {
    if (!cur.current) return
    setSaving(true)
    const r = await saveList(cur.current, 0, true)
    setSaving(false)
    locked.current = false; dirty.current = false
    if (r.ok) { rev.current = r.value.rev; setConflict(null); setProblem(null) } else { setConflict(null); setProblem(r.problem) }
  }
  const takeTheirs = () => {
    const c = conflict?.current
    if (c) { locked.current = false; dirty.current = false; adopt(c); setConflict(null) } else { void reload() }
  }

  const move = (i: number, to: number) => change((d) => {
    if (to < 0 || to >= d.items.length) return d
    const items = d.items.slice(); const [x] = items.splice(i, 1); items.splice(to, 0, x)
    let next = d.next ?? null
    if (next === i) next = to
    else if (next != null && i < next && to >= next) next -= 1
    else if (next != null && i > next && to <= next) next += 1
    return { ...d, items, next }
  })
  const remove = (i: number) => change((d) => {
    const items = d.items.filter((_, k) => k !== i)
    const next = d.next == null ? null : d.next === i ? null : d.next > i ? d.next - 1 : d.next
    return { ...d, items, next }
  })
  const del = async () => {
    if (!cur.current) return
    const r = await deleteList(id, rev.current)
    if (!r.ok) {
      if (r.problem.kind === 'conflict') { locked.current = true; setConflict({ current: r.problem.current }) } else setProblem(r.problem)
      setConfirmDel(false)
      return
    }
    const gonedoc = r.value
    notify({
      text: t('sky.lists.deleted', { name: gonedoc.name }),
      undo: async () => { await createList({ id: gonedoc.id, name: gonedoc.name, items: gonedoc.items, next: gonedoc.next ?? null }) },
    })
    back()
  }

  if (problem?.kind === 'missing' || (!doc && problem)) return <><p className="err" role="alert">{problem ? problemText(problem) : ''}</p><div className="btnrow"><button type="button" onClick={back}>{t('sky.lists.back')}</button></div></>
  if (!doc) return <p className="hint-text sky-empty" role="status">{t('sky.loading')}</p>
  const nextRef = doc.next != null ? doc.items[doc.next]?.ref : null

  return (
    <div className="sky-listview" data-testid="sky-listview">
      <div className="sky-lhead">
        <button type="button" className="sky-back2" onClick={back} data-testid="sky-list-back"><svg viewBox="0 0 12 12" width="14" height="14" aria-hidden="true"><path d="M8 2L4 6l4 4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg><span>{t('sky.lists.back')}</span></button>
        <button type="button" className="sky-iconbtn" aria-label={t('sky.lists.rename')} onClick={() => setRenaming(doc.name)} data-testid="sky-list-rename"><Pen /></button>
        <button type="button" className="sky-iconbtn" aria-label={t('sky.lists.delete')} onClick={() => setConfirmDel(true)} data-testid="sky-list-delete"><Cross /></button>
      </div>
      {renaming != null ? (
        <form className="sky-newlist" onSubmit={(e) => { e.preventDefault(); const n = renaming.trim(); if (n) { change((d) => ({ ...d, name: n })); setRenaming(null) } }}>
          <input value={renaming} maxLength={120} autoFocus autoComplete="off" aria-label={t('sky.lists.rename_label')} onChange={(e) => setRenaming(e.target.value)} data-testid="sky-rename-input" />
          <button type="submit" className="primary" data-testid="sky-rename-save">{t('sky.lists.save')}</button>
          <button type="button" onClick={() => setRenaming(null)}>{t('sky.lists.cancel')}</button>
        </form>
      ) : <h3 className="sky-lname" data-testid="sky-list-name">{doc.name}</h3>}
      <p className="hint-text sky-saving" role="status" aria-live="polite">{saving ? t('sky.lists.saving') : t('sky.lists.count', { count: doc.items.length })}</p>
      {confirmDel && (
        <div className="needs sky-note" role="alertdialog" aria-labelledby="sky-del-h" data-testid="sky-del-confirm">
          <b id="sky-del-h">{t('sky.lists.delete_q', { name: doc.name })}</b><p>{t('sky.lists.delete_text')}</p>
          <div className="btnrow"><button type="button" className="grow" onClick={() => setConfirmDel(false)}>{t('sky.lists.cancel')}</button><button type="button" className="danger grow" onClick={() => { void del() }} data-testid="sky-del-yes">{t('sky.lists.delete_yes')}</button></div>
        </div>
      )}
      {conflict && (
        <div className="needs sky-note" role="alert" data-testid="sky-conflict">
          <b>{conflict.current ? t('sky.lists.conflict_title') : t('sky.lists.conflict_gone_title')}</b>
          <p>{conflict.current ? t('sky.lists.conflict_text') : t('sky.lists.conflict_gone_text')}</p>
          <div className="btnrow">
            <button type="button" className="grow" onClick={takeTheirs} data-testid="sky-conflict-reload">{t('sky.lists.reload')}</button>
            {conflict.current && <button type="button" className="grow" onClick={() => { void keepMine() }} data-testid="sky-conflict-mine">{t('sky.lists.keep_mine')}</button>}
          </div>
        </div>
      )}
      {problem && !conflict && <p className="err" role="alert" data-testid="sky-list-err">{problemText(problem)}</p>}
      {doc.items.length === 0 ? (
        <div className="sky-empty" data-testid="sky-list-empty"><b>{t('sky.lists.items_empty_title')}</b><p>{t('sky.lists.items_empty_text')}</p></div>
      ) : (
        <ol className="sky-items" data-testid="sky-items">
          {doc.items.map((it, i) => {
            const label = refLabel(it.ref, own)
            const isOwn = it.ref.startsWith('user:')
            return (
              <li key={it.ref} className="sky-item" data-testid="sky-item" data-ref={it.ref}>
                <span className="sky-num" aria-hidden="true">{i + 1}</span>
                <button type="button" className="sky-row sky-itemmain" onClick={() => pick(it.ref)} data-testid="sky-item-open">
                  <span className="sky-row-name">{label}</span>
                  <ul className="sky-dots sky-row-meta">{[isOwn ? t('sky.own.mark') : null, nextRef === it.ref ? t('sky.lists.next') : null].filter((x): x is string => !!x).map((x) => <li key={x}>{x}</li>)}</ul>
                  {it.note ? <span className="sky-note-text" data-testid="sky-item-note">{it.note}</span> : null}
                </button>
                <div className="sky-itemact">
                  <button type="button" className="sky-iconbtn" disabled={i === 0} aria-label={t('sky.lists.up', { name: label })} onClick={() => move(i, i - 1)} data-testid="sky-item-up"><Arrow up /></button>
                  <button type="button" className="sky-iconbtn" disabled={i === doc.items.length - 1} aria-label={t('sky.lists.down', { name: label })} onClick={() => move(i, i + 1)} data-testid="sky-item-down"><Arrow up={false} /></button>
                  <button type="button" className="sky-iconbtn" aria-label={t('sky.lists.note_edit', { name: label })} onClick={() => setNoting({ i, text: it.note ?? '' })} data-testid="sky-item-note-edit"><Pen /></button>
                  <button type="button" className="sky-iconbtn" aria-label={t('sky.lists.remove', { name: label })} onClick={() => remove(i)} data-testid="sky-item-remove"><Cross /></button>
                </div>
                {noting?.i === i && (
                  <form className="sky-newlist sky-noteform" onSubmit={(e) => { e.preventDefault(); const text = noting.text.trim(); change((d) => ({ ...d, items: d.items.map((x, k) => (k === i ? { ref: x.ref, ...(text ? { note: text } : {}) } : x)) })); setNoting(null) }}>
                    <input value={noting.text} maxLength={500} autoFocus autoComplete="off" aria-label={t('sky.lists.note_label', { name: label })} onChange={(e) => setNoting({ i, text: e.target.value })} data-testid="sky-note-input" />
                    <button type="submit" className="primary" data-testid="sky-note-save">{t('sky.lists.save')}</button>
                    <button type="button" onClick={() => setNoting(null)}>{t('sky.lists.cancel')}</button>
                  </form>
                )}
              </li>
            )
          })}
        </ol>
      )}
    </div>
  )
}
