// Review's *no goal set* is a link to the place where a goal is typed: the target's Inspector on Night (the selected filter's box). The request is read once, by that field.
import { goTo } from '../../shell/route'
import { setSelection } from '../../shell/selection'
import { selectTarget, type PlanTargetDoc } from '../plan/api'
import { selectNode } from './model'

let wanted: string | null = null
export const wantedGoal = () => wanted
export const goalShown = () => { wanted = null }

export function openGoal(x: PlanTargetDoc): void {
  wanted = x.id
  selectTarget(x.id); selectNode(x.id); setSelection('plan', x.object.id)
  goTo('#/sequence')
}
