// The box as a device: where it saves, how much room, and whether tonight's plan fits (frames of the camera's present size).
import type { Status } from '../../api'
import { framesLeft, useStorage } from '../../components/Storage'
import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { useNightPlan } from '../monitor/data'

const size = (bytes: number) => (bytes >= 1e12 ? t('deepsky.rig.tb', { n: (bytes / 1e12).toFixed(1) }) : t('deepsky.rig.gb', { n: Math.round(bytes / 1e9) }))

export interface BoxFacts { where: string; fit: number | null; need: number; tight: boolean; used: number; line: string }

export function useBox(c: PanelCtx): BoxFacts | null {
  const { data } = useStorage()
  const { check } = useNightPlan(c)
  const st: Status | null = c.status
  const cur = data?.current
  if (!cur) return null
  const need = (check?.targets ?? []).filter((x) => x.status === 'imaged').reduce((n, x) => n + Math.max(0, x.frames_total - x.frames_done), 0)
  if (!cur.available) return { where: t('deepsky.rig.box_gone', { name: cur.label }), fit: null, need, tight: true, used: 0, line: cur.problem ?? '' }
  const where = cur.sd_card ? t('deepsky.rig.box_sd') : cur.internal ? t('deepsky.rig.box_internal') : cur.label
  const free = cur.free != null ? size(cur.free) : null
  const fit = framesLeft(cur, st)?.frames ?? null
  const tight = fit != null && need > 0 && fit < need
  const count = fit == null ? '' : fit > 30_000 ? t('deepsky.rig.fit_many') : t('deepsky.rig.fit', { fit })
  const line = [count, need > 0 ? t('deepsky.rig.plan_needs', { need }) : ''].filter(Boolean).join(' · ')
  const used = need > 0 && fit != null ? Math.min(1, need / Math.max(1, fit)) : cur.total && cur.free != null ? 1 - cur.free / cur.total : 0
  return { where: free ? t('deepsky.rig.box_free', { name: where, free }) : where, fit, need, tight, used, line: line || (free ?? '') }
}
