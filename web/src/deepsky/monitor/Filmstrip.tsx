import { useEffect, useRef, useState } from 'react'
import { t } from '../../i18n'
import { useBoxSrc } from '../../fleet/boxSrc'
import type { FrameRec } from '../history'

const SHOWN = 13

/** The small picture of a saved frame. It is made at the lowest priority when the frame is counted (503 until it is): asked for again, a few times. */
export function Thumb({ runId, n, big }: { runId: string; n: number; big?: boolean }) {
  const [again, setAgain] = useState(0)
  const [failed, setFailed] = useState(false)
  const timer = useRef<ReturnType<typeof setTimeout>>()
  useEffect(() => () => clearTimeout(timer.current), [])
  // on a managed computer the picture is fetched from THAT computer with its key (ADR 0093); '' while it is on its way
  const src = useBoxSrc(`/api/run/${encodeURIComponent(runId)}/frames/${n}/thumb.jpg?try=${again}`)
  if (failed && again >= 8) return <span className="film-none" aria-hidden="true" />
  if (!src) return <span className="film-none" aria-hidden="true" />
  return <img className={big ? 'ds-picture' : 'film-th'} src={src} alt="" draggable={false}
    onError={() => { setFailed(true); clearTimeout(timer.current); if (again < 8) timer.current = setTimeout(() => setAgain((a) => a + 1), 4000) }} />
}

/** The last frames under the picture, each with its number and a quality bar (a left-out frame is marked); a tap shows that frame on the picture. */
export function Filmstrip({ runId, frames, shown, pick, grew = 0 }: { runId: string; frames: FrameRec[]; shown: number | null; pick: (n: number | null) => void; /** how many of the newest frames are over the star-size threshold */ grew?: number }) {
  const last = frames.filter((f) => f.n != null).slice(-SHOWN)
  if (last.length === 0) return null
  return (
    <div className="film" role="group" aria-label={t('deepsky.mon.film')} data-testid="ds-film">
      <span className="film-lab" aria-hidden="true">{t('deepsky.mon.film')}</span>
      <div className="film-row">
        {last.map((f, i) => {
          const out = !!f.left_out && !f.put_back
          return (
            <button key={f.file} type="button" className={out ? 'fr out' : i >= last.length - grew ? 'fr grew' : 'fr'} aria-pressed={shown === f.n} data-testid="ds-film-frame" data-n={f.n} data-out={out ? '' : undefined}
              aria-label={t(out ? 'deepsky.mon.film_frame_out' : 'deepsky.mon.film_frame', { n: f.n! })} onClick={() => pick(shown === f.n ? null : f.n!)}>
              <Thumb runId={runId} n={f.n!} />
              <span className="q" aria-hidden="true" />
              <span aria-hidden="true">{f.n}</span>
            </button>
          )
        })}
      </div>
    </div>
  )
}
