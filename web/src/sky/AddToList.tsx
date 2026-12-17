import { useEffect, useRef, useState } from 'react'
import { t } from '../i18n'
import { addToList, createList, ListSummary, listLists, removeFromList } from './listsApi'
import { problemText, rememberName } from './listsText'
import type { SkyObject } from './skyApi'

/** The mark of an object of your own on its card, and the note when it carries the name of a catalogue object (the server says so: `copies_catalogue`). */
export function OwnMark({ o }: { o: SkyObject }) {
  if (o.source !== 'user') return null
  return (
    <div className="sky-own" data-testid="sky-own">
      <span className="sky-tag">{t('sky.own.mark')}</span>
      {o.copies_catalogue && <p className="hint-text" data-testid="sky-own-copies">{t('sky.own.copies')}</p>}
    </div>
  )
}

/**
 * "Add to list" on the object card: pick a list (or make one), and the answer says which list it went to, with Undo. The row opens nothing else and moves
 * nothing: the list holds a reference and the Go to stays the card's own button.
 */
export function AddToList({ id, name }: { id: string; name: string }) {
  const [open, setOpen] = useState(false)
  const [lists, setLists] = useState<ListSummary[] | null>(null)
  const [creating, setCreating] = useState(false)
  const [newName, setNewName] = useState('')
  const [busy, setBusy] = useState(false)
  const picker = useRef<HTMLDivElement>(null)
  const [status, setStatus] = useState<{ text: string; undo?: { list: string } ; bad?: boolean } | null>(null)

  // the Go to foot is sticky at the bottom of the card: the picker is brought to the middle so it is never under it
  useEffect(() => { if (open && lists) picker.current?.scrollIntoView({ block: 'center' }) }, [open, lists, creating])

  const load = async () => {
    const r = await listLists()
    if (r.ok) { setLists(r.value.lists); setCreating(r.value.lists.length === 0) } else setStatus({ text: problemText(r.problem), bad: true })
  }
  const toggle = () => {
    if (open) { setOpen(false); return }
    setOpen(true); setStatus(null)
    void load()
  }
  const finish = (listName: string, listId: string) => {
    rememberName(id, name)
    setStatus({ text: t('sky.add.done', { name, list: listName }), undo: { list: listId } })
    setOpen(false); setNewName('')
  }
  const into = async (l: ListSummary) => {
    if (busy) return
    setBusy(true)
    const r = await addToList(l.id, id)
    setBusy(false)
    if (r.ok) finish(l.name, l.id)
    else setStatus({ text: r.problem.kind === 'duplicate' ? t('sky.add.already', { name, list: l.name }) : problemText(r.problem), bad: true })
    if (!r.ok) setOpen(false)
  }
  const make = async () => {
    const n = newName.trim()
    if (!n || busy) return
    setBusy(true)
    const r = await createList({ name: n, items: [{ ref: id }] })
    setBusy(false)
    if (r.ok) finish(r.value.name, r.value.id)
    else setStatus({ text: problemText(r.problem), bad: true })
  }
  const undo = async () => {
    if (!status?.undo) return
    const r = await removeFromList(status.undo.list, id)
    setStatus(r.ok ? { text: t('sky.add.undone') } : { text: problemText(r.problem), bad: true })
  }

  return (
    <div className={`sky-add${open ? ' open' : ''}`} data-testid="sky-add" data-tour="sky-add">
      <button type="button" className="wide" aria-expanded={open} onClick={toggle} data-testid="sky-add-button">{t('sky.add.button')}</button>
      <div className="sky-add-status" role="status" data-testid="sky-add-status">
        {status && <><span className={status.bad ? 'err' : ''}>{status.text}</span>{status.undo && <button type="button" className="small" onClick={() => { void undo() }} data-testid="sky-add-undo">{t('sky.lists.undo')}</button>}</>}
      </div>
      {open && (
        <div className="sky-picker" ref={picker} role="group" aria-label={t('sky.add.pick')} data-testid="sky-picker">
          {lists == null ? <p className="hint-text">{t('sky.loading')}</p> : (
            <>
              <ul className="sky-results">
                {lists.map((l) => (
                  <li key={l.id}><button type="button" className="sky-row" onClick={() => { void into(l) }} data-testid="sky-pick-list"><span className="sky-row-name">{l.name}</span><span className="sky-row-meta">{t('sky.lists.count', { count: l.count })}</span></button></li>
                ))}
              </ul>
              {creating ? (
                <form className="sky-newlist" onSubmit={(e) => { e.preventDefault(); void make() }}>
                  <input value={newName} maxLength={120} autoFocus autoComplete="off" aria-label={t('sky.lists.new_name')} placeholder={t('sky.lists.new_placeholder')} onChange={(e) => setNewName(e.target.value)} data-testid="sky-pick-newname" />
                  <button type="submit" className="primary" aria-disabled={!newName.trim() || busy} data-testid="sky-pick-create">{t('sky.add.create')}</button>
                </form>
              ) : <button type="button" className="wide" onClick={() => setCreating(true)} data-testid="sky-pick-new">{t('sky.lists.new')}</button>}
            </>
          )}
        </div>
      )}
    </div>
  )
}
