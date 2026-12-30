import type { HTMLAttributes, ReactNode } from 'react'

/** The tone of a badge: a colour AND a word (DESIGN.md, State badges). `run` is the ember: something running or in progress; `plain` has no state colour. */
export type BadgeTone = 'ok' | 'warn' | 'bad' | 'info' | 'run' | 'plain'

/**
 * The one badge of both products (owner, 2026-12-30; replaces `.upd-badge`, `.sbar-ver-badge`, `.warm-badge`, `.runbar-badge`, `.eq-badge`): a word in a
 * pill with a coloured border and ink, no fill. The word is in sentence case in the catalog; the capitals come from CSS (`text-transform`), so a
 * translator never types them. Pass an icon (`ToneIcon`) as `icon` when the tone must not be the only signal.
 */
export function Badge({ tone = 'plain', icon, className, children, ...rest }: { tone?: BadgeTone; icon?: ReactNode; className?: string; children: ReactNode } & Omit<HTMLAttributes<HTMLSpanElement>, 'className' | 'children'>) {
  return <span {...rest} className={`badge${tone === 'plain' ? '' : ` ${tone}`}${className ? ` ${className}` : ''}`}>{icon}{children}</span>
}

/** The tone of the run bar's state word (`ready`, `running`, `needs`, ...). */
export function runTone(state: string): BadgeTone {
  return state === 'running' || state === 'ready' ? 'ok' : ['needs', 'unguided', 'paused', 'waiting', 'cannot'].includes(state) ? 'warn' : state === 'failed' || state === 'unsafe' ? 'bad' : 'plain'
}
