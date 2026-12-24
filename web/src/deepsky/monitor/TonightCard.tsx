import { t } from '../../i18n'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { formatTime, serverTime } from '../../timeofday'
import { NightStrip, useNight } from '../plan/Tonight'
import { activeRun } from '../plan/run'
import { TargetDisc } from '../TargetDisc'
import { useBoxNow, useNightPlan } from './data'
import { labelOf, mosaicOf, panelsOf, runPlace } from '../mosaic/model'
import { TargetPanels } from '../mosaic/PanelsCard'
import '../plan/timeline.css'
import '../target.css'

/** The Monitor's first card (approved visual design, visual/07-monitor): the night strip, then what comes next. It only reports; the run bar acts. */
function Body({ c }: { c: PanelCtx }) {
  const status = c.status
  const { doc, check, recording } = useNightPlan(c)
  const [read] = useNight(doc?.night ?? null, recording)
  const now = useBoxNow(status)
  if (read.kind === 'nosite') return <p className="hint-text" data-testid="mon-tonight-nosite">{t('plan.tonight.no_site')}</p>
  if (read.kind !== 'night') return <p className="hint-text" role="status">{read.kind === 'failed' ? read.text : t('plan.tonight.loading')}</p>
  const n = read.night
  const run = activeRun(status)
  const lines = check?.timeline ?? []
  const next = (kind: string) => lines.find((l) => l.kind === kind && l.t > now)
  const targets = (check?.targets ?? []).filter((x) => x.start && x.end)
  const of = (id: string) => doc?.form.targets.find((x) => x.id === id)
  const place = run ? runPlace(run, doc) : null
  const coming = run ? targets.find((x) => x.number > place!.number) : targets[0]
  // the mosaic in hand: its grid, and the panel that comes next in the model night
  const mz = mosaicOf(place?.target)
  const visits = place?.panel ? check?.targets.find((x) => x.id === place.target?.id)?.panels : undefined
  const here = visits?.findIndex((q) => q.panel === place!.panel!.id && q.end && q.end.t > now) ?? -1
  const visit = here >= 0 ? visits!.slice(here + 1).find((q) => q.start) : null
  const nextPanel = visit && mz ? panelsOf(mz).find((q) => q.id === visit.panel) : null
  const filters = coming ? [...new Set((of(coming.id)?.blocks ?? []).filter((b) => b.enabled && b.filter).map((b) => b.filter!))] : []
  const soon = [
    next('autofocus') && t('deepsky.mon.autofocus_at', { time: serverTime(next('autofocus')!.t_local) }),
    next('flip') && t('deepsky.mon.flip_at', { time: serverTime(next('flip')!.t_local) }),
  ].filter(Boolean)
  const dark = n.dark[0]
  return (
    <div className="mon-tonight" data-testid="mon-tonight">
      <NightStrip n={n} check={check} doc={doc} now={now} names />
      {place?.target && mz && <TargetPanels c={c} target={place.target} now={place.panel?.id} />}
      <dl className="mon-kv">
        {nextPanel && visit?.start && <><dt>{t('deepsky.mon.next')}</dt><dd data-testid="mon-next-panel">{t('mosaic.next_panel', { panel: labelOf(nextPanel), time: serverTime(visit.start.t_local) })}</dd></>}
        {run
          ? soon.length > 0 && <><dt>{t('deepsky.mon.next')}</dt><dd data-testid="mon-next">{soon.join(' · ')}</dd></>
          : dark && <><dt>{t('deepsky.mon.dark')}</dt><dd data-testid="mon-dark">{t('deepsky.mon.dark_from', { time: serverTime(dark.start.t_local) })}</dd></>}
        {coming && of(coming.id) && (
          <><dt>{t(run ? 'deepsky.mon.then' : 'deepsky.mon.first')}</dt>
            <dd data-testid="mon-then"><TargetDisc n={coming.number} /> {filters.length
              ? t('deepsky.mon.target_at_filters', { target: of(coming.id)!.object.name, time: serverTime(coming.start!.t_local), filters: filters.join(', ') })
              : t('deepsky.mon.target_at', { target: of(coming.id)!.object.name, time: serverTime(coming.start!.t_local) })}</dd></>
        )}
      </dl>
      {!doc && <p className="hint-text">{t('plan.tonight.no_plan')}</p>}
    </div>
  )
}

export const monitorTonight: Partial<PanelSpec> = {
  data: { status: ['plan_run', 'capture.state'] },
  actions: [],
  summary: (c) => ({ text: { key: 'deepsky.mon.clock', params: { time: formatTime(new Date(c.status?.server_time_unix_ms ?? Date.now()), { hour: '2-digit', minute: '2-digit' }) } } }),
  render: (c) => <Body c={c} />,
}
