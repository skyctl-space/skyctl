import { ReactNode, useSyncExternalStore } from 'react'
import type { Status } from '../api'
import type { StorageData } from '../components/Storage'

/**
 * The sections of Settings (ADR 0056). A section is data plus a `render`; the shell (`SettingsShell`) owns the dialog, the list, the hash routes
 * and the deep links and names no section. The solar UI registers its own (`sections.tsx`); a deep-sky UI registers its own later, replaces a shared
 * one by registering the same `id`, or hides one with `when`.
 */
export type IconName = 'box' | 'lock' | 'remote' | 'globe' | 'pin' | 'drive' | 'power' | 'sliders' | 'help' | 'sky' | 'plug' | 'chip' | 'refresh' | 'shield' | 'cloud' | 'bell'
export type Role = 'device' | 'admin'

/** What the pages and the list read: what a section needs and nothing of the app shell. */
export interface Ctx {
  status: Status | null
  /** the kind of box this UI drives (`solar` for this one): sections may show or hide by it */
  mode: string
  role: Role
  /** a recording runs: a control that would disturb it is greyed, with its reason, by the page */
  recording: boolean
  storage: StorageData | null
  openFiles: (path?: string) => void
  openSettings: (id?: string, task?: string) => void
}

export interface Summary { text: string; tone?: 'ok' | 'warn' | 'bad'; tag?: string }
export interface Nav { task?: string; go: (task?: string) => void }

export interface Section {
  id: string
  /** a task that takes the whole dialog, without the list beside it (the horizon's editor) */
  wide?: (task: string) => boolean
  /** a function when the words depend on the language (the page renders again when it changes) */
  title: string | (() => string)
  icon: IconName
  group: string
  order: number
  /** `box`: kept on the box. `device`: kept on this phone (Language). */
  scope: 'box' | 'device'
  /** the list's status line, from the status */
  summary: (c: Ctx) => Summary
  /** `hide` is for hardware or mode (a Pi supply that is not there), `grey` (with its reason) for a role */
  when?: (c: Ctx) => 'show' | 'hide' | { grey: string }
  /** `partly`: the page greys its own controls while a recording runs (the list shows a padlock) */
  safeDuringRecording: boolean | 'partly'
  /** has an action that asks to confirm */
  danger?: boolean
  /** words a later search matches */
  keywords?: string[]
  minRole?: Role
  /** the tour's and the tests' name for this section's page (`data-tour`): default `settings-<id>` */
  tour?: string
  /** later: a security-only dot on the gear and on the row (one meaning: this needs attention). The Security section registers it: a box with no password. */
  attention?: (c: Ctx) => boolean
  render: (c: Ctx, nav: Nav) => ReactNode
}

export interface Group { id: string; title: () => string; order: number }

const sections = new Map<string, Section>()
const groups = new Map<string, Group>()
const listeners = new Set<() => void>()
let version = 0
const bump = () => { version++; listeners.forEach((f) => f()) }

/** Registers a section; a second registration with the same id replaces the first and keeps its place in the order of registration. */
export function registerSection(s: Section): void {
  sections.set(s.id, s)
  bump()
}
export function unregisterSection(id: string): void {
  if (sections.delete(id)) bump()
}
export function registerGroup(g: Group): void {
  groups.set(g.id, g)
  bump()
}
export const titleOf = (s: Section): string => (typeof s.title === 'function' ? s.title() : s.title)
export const sectionById = (id: string | null | undefined): Section | undefined => (id ? sections.get(id) : undefined)
export const groupTitle = (id: string): string => groups.get(id)?.title() ?? id

/** Subscribes a component to the registry (a section registered later shows up). */
export function useRegistry(): number {
  return useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => version)
}

export interface Visible { section: Section; state: 'show' | { grey: string } }
const RANK: Record<Role, number> = { device: 0, admin: 1 }

/** The sections to list: filtered by `when` and the role, in groups (by the group's order) and sorted by `order` then by title. */
export function visibleGroups(c: Ctx): { group: string; items: Visible[] }[] {
  const out = new Map<string, Visible[]>()
  for (const s of sections.values()) {
    const w = s.when ? s.when(c) : 'show'
    if (w === 'hide') continue
    const need = s.minRole ?? 'device'
    const state: Visible['state'] = RANK[c.role] < RANK[need] ? { grey: '' } : w
    const list = out.get(s.group) ?? []
    list.push({ section: s, state })
    out.set(s.group, list)
  }
  return [...out.entries()]
    .map(([group, items]) => ({ group, items: items.sort((a, b) => a.section.order - b.section.order || titleOf(a.section).localeCompare(titleOf(b.section))) }))
    .sort((a, b) => (groups.get(a.group)?.order ?? 1000) - (groups.get(b.group)?.order ?? 1000) || a.group.localeCompare(b.group))
}

/** The gear's one dot: a section says it needs attention (security only, by the rule of ADR 0056). */
export function needsAttention(c: Ctx): boolean {
  for (const s of sections.values()) if (s.attention?.(c) && (s.when ? s.when(c) !== 'hide' : true)) return true
  return false
}

// a deep-sky UI, or a test, registers its sections through this name before the page is drawn or later; the list draws again
if (typeof window !== 'undefined') (window as unknown as { skyctlSettings: unknown }).skyctlSettings = { registerSection, registerGroup, unregisterSection }
