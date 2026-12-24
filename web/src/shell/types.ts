/**
 * The panel registry contract (UI shell contract, section C.1): a required core of nine fields and optional extensions. This folder is the shell: it names no
 * panel and imports nothing from an app (`src/deepsky`); it moves to `web/packages/shell` with the kit and the client (stages S1 and S2).
 */
import type { ReactNode } from 'react'
import type { Status } from '../api'

export type Role = 'observer' | 'controller' | 'admin'
export type BoxMode = 'solar' | 'deepsky'
export type SizeClass = 'phone' | 'tablet' | 'laptop' | 'desktop'
export type Orientation = 'landscape' | 'portrait'
export type WorkspaceId = 'plan' | 'frame' | 'sequence' | 'monitor' | 'review' | 'equipment' | 'logs'
/** `fleet` is not a workspace: it is the screen above them (`#fleet`), where fleet-level panels live. */
export type PlaceId = WorkspaceId | 'fleet'
export type Region = 'main' | 'right' | 'float' | 'left' | 'bottom'
export type Density = 'fine' | 'touch' | 'gloves'
export type Destination = 'glance' | 'live' | 'run' | 'alerts' | 'scopes' | 'more'
export type MsgKey = string
export interface Msg { key: MsgKey; params?: Record<string, string | number> }
export type RouteTag = 'read' | 'debug' | 'session' | 'settings' | 'moves' | 'destructive' | 'test'
export type Confirm = 'none' | 'inline' | 'hold' | 'typed' | 'lease'

export interface Size { w: number; h: number }
/** `collapsed`: it starts as a strip (the cap of open panels and the frames' "three panels plus strips"). */
export interface Dock { region: Region; stack?: string; basis?: number; grow?: number; collapsed?: boolean }
export type PerClass<T> = Partial<Record<SizeClass | '*', T>>
export interface Placement { workspace: PlaceId; defaultDock: PerClass<Dock | 'hidden'>; order: number; small?: boolean }

export interface DataNeeds { status?: string[]; glance?: string[]; boxes?: 'focused' | 'each' }
export interface ActionSpec { id: string; route: string; tag: RouteTag; confirm: Confirm; rescue?: boolean; minRole?: Role }

export interface PanelCtx {
  status: Status | null
  size: SizeClass; orientation: Orientation; region: Region
  role: Role
  link: { state: 'live' | 'lost' }
  density: Density
  /** a phone shows status and the rescue actions, nothing else that acts */
  phone: boolean
  /** the phone's destination the panel is drawn on */
  screen?: Destination
  /** the workspace the panel is drawn in (a panel placed in several tells them apart by it; the shell still names no panel) */
  workspace?: WorkspaceId
}
export type PanelState =
  | { kind: 'ready' }
  | { kind: 'empty'; text: Msg; next?: { label: Msg; go: () => void } }
  | { kind: 'grey'; reason: Msg }
  | { kind: 'busy'; what: Msg; step?: Msg; progress?: number }
export type PhoneForm =
  | { kind: 'glance'; order: number }
  | { kind: 'screen'; destination: 'live' | 'run' | 'alerts' | 'scopes' | 'more'; readOnly: boolean }
  | { kind: 'none'; why: string }

export interface PanelCore {
  id: string
  title: MsgKey
  icon: string
  workspaces: Placement[]
  minRole: Role
  data: DataNeeds
  actions: ActionSpec[]
  phone: PhoneForm
  state: (c: PanelCtx) => PanelState
  render: (c: PanelCtx) => ReactNode
}
export interface PanelExtensions {
  minSize?: PerClass<Size>
  canHide?: boolean
  /** absent, not greyed, while this is true (the rail's rotator rule, ADR 0045: a card for a device most setups lack would only clutter the column; the connection stays in Equipment) */
  absent?: (c: { status: Status | null; place?: PlaceId }) => boolean
  /** what stands in the card's header beside its title (a two-way switch of the view); the card with one has no state badge */
  header?: (c: PanelCtx) => ReactNode
  /** the card's name by what it shows (the rig's name, the chosen device); the title names the panel everywhere else */
  heading?: (c: PanelCtx) => ReactNode
  canUndock?: boolean
  /** registered but not built: it is in `#kit` and in panels.md, and never drawn (no placement, no phone card, no More entry) until it has behaviour */
  unbuilt?: boolean
  /** the width (px) this panel needs in the main area for what it docks (the map panel's rail: 880); where the column beside it would leave less, the column starts hidden behind the toolbar's *Column* button (ADR 0084, a width rule and not a device rule) */
  needsWidth?: (workspace: PlaceId) => number
  /** the panel's own entries of its header menu, above the layout ones */
  menu?: (c: PanelCtx) => { id: string; label: string; go: () => void }[]
  /** the workspaces under which More lists the panel on a phone (default: the first of its placements) */
  phoneIn?: WorkspaceId[]
  summary?: (c: { status: Status | null }) => { text: Msg; tone?: 'ok' | 'warn' | 'bad' | 'info' | 'off' } | null
  /** what a panel that cannot be hidden and has rescue actions shows in the 48 px bar at the foot of the workspace while the right region is hidden (*Map only*) */
  foot?: (c: PanelCtx) => ReactNode
}
export type PanelSpec = PanelCore & PanelExtensions
