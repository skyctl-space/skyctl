import { useCallback, useEffect, useState } from 'react'
import { api } from '../api'
import { ErrorLine } from './ui'
import { t as tx, rich } from '../i18n'

interface Tag { full: string; tag: string }
interface Tags { camera: Tag[]; setup: Tag[] }

/** The short names that go into folder and file names (saturn_ASI533MC-Pro_c11-barlow2x): one per camera and per optical setup. */
export function FolderTags() {
  const [tags, setTags] = useState<Tags | null>(null)
  const [draft, setDraft] = useState<Record<string, string>>({})
  const [err, setErr] = useState<string | null>(null)
  const [saved, setSaved] = useState<string | null>(null)
  const load = useCallback(() => { api('GET', '/tags').then((t) => setTags(t as Tags)).catch((e: Error) => setErr(e.message)) }, [])
  useEffect(load, [load])
  const save = async (scope: 'camera' | 'setup', t: Tag) => {
    const key = `${scope}|${t.full}`
    const next = (draft[key] ?? t.tag).trim()
    if (next === t.tag) return
    setErr(null); setSaved(null)
    try {
      await api('PUT', '/tags', { scope, full: t.full, tag: next })
      setSaved(tx('foldertags.full_new_folders_and_files', { full: t.full, next }))
      setDraft((d) => { const c = { ...d }; delete c[key]; return c })
      load()
    } catch (e) { setErr((e as Error).message) }
  }
  const rows = (scope: 'camera' | 'setup', list: Tag[]) => list.map((t) => {
    const key = `${scope}|${t.full}`
    return (
      <div className="field" key={key}>
        <label htmlFor={`tag-${key}`}>{t.full}</label>
        <div className="btnrow tight">
          <input id={`tag-${key}`} className="grow" value={draft[key] ?? t.tag} onChange={(e) => setDraft({ ...draft, [key]: e.target.value })} onKeyDown={(e) => { if (e.key === 'Enter') save(scope, t) }} autoCapitalize="off" autoCorrect="off" spellCheck={false} />
          <button type="button" disabled={(draft[key] ?? t.tag).trim() === t.tag} onClick={() => save(scope, t)}>{tx('foldertags.save')}</button>
        </div>
      </div>
    )
  })
  return (
    <div>
      <p className="hint-text">{rich('foldertags.folders_and_files_are_named')}</p>
      {tags && tags.camera.length > 0 && <><h4>{tx('foldertags.cameras')}</h4>{rows('camera', tags.camera)}</>}
      {tags && tags.setup.length > 0 && <><h4>{tx('foldertags.optical_setups')}</h4>{rows('setup', tags.setup)}</>}
      {tags && tags.camera.length === 0 && tags.setup.length === 0 && <p className="hint-text">{tx('foldertags.open_a_camera_or_save')}</p>}
      {saved && <div className="hint-text" role="status">{saved}</div>}
      <ErrorLine error={err} />
    </div>
  )
}
