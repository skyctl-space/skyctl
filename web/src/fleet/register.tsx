// The fleet's panel and its alerts list, registered only when the box says the fleet is on (`status.fleet`, ADR 0093): with it off neither the panel nor the list
// of every box exists.
import { panelById, registerPanel } from '../shell/registry'
import { registerHelp } from '../shell/helpTopics'
import { FleetAlerts, FleetScreen } from './Screen'

let done = false
export function registerFleet(): void {
  if (done) return
  done = true
  registerPanel({ id: 'ds.fleet', title: 'deepsky.p_fleet', icon: 'scopes', workspaces: [{ workspace: 'fleet', order: 10, defaultDock: { '*': { region: 'main' } } }], phone: { kind: 'screen', destination: 'scopes', readOnly: true }, minRole: 'controller', canHide: false, data: {}, actions: [], state: () => ({ kind: 'ready' }), render: () => <FleetScreen /> })
  // the box's own notices stay where they are; on the All scopes screen (no workspace) the list is every box's
  const alerts = panelById('ds.alerts')
  if (alerts) registerPanel({ ...alerts, render: (c) => (!c.workspace && !c.screen ? <FleetAlerts /> : alerts.render(c)) })
  registerHelp({ id: 'ds.fleet', title: 'deepsky.p_fleet', key: 'help.panel.fleet', manual: 'deep-sky#several-telescopes' })
}
