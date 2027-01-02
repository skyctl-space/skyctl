import type { ReactNode } from 'react'
import type { Status } from '../api'
import type { HopReturn } from './location'

/** The answer of `GET /api/box` (and of `PUT /api/box`). */
export interface BoxInfo {
  box_id: string
  name: string
  mode: string
  deepsky_beta_ack?: boolean
  setup: { step: string; done_at: string | null }
  hostname: string | null
  addresses: string[]
  ports: number[]
  version: string
}

export type StepId = 'welcome' | 'size' | 'name' | 'mode' | 'location' | 'password' | 'phone' | 'colour' | 'done'
/** The server's own steps that the wizard moves (`name` is the first and needs no move). */
export type ServerStep = 'mode' | 'location' | 'password' | 'phone' | 'done'

export interface StepProps {
  status: Status
  box: BoxInfo | null
  /** the box was already set up: this is "Run setup again", nothing moves the setup step */
  rerun: boolean
  /** writes what the step collected and, going forward, moves the setup step (never backward, never in a rerun) */
  save: (patch: { name?: string; mode?: string; deepsky_beta_ack?: boolean }, to?: ServerStep) => Promise<void>
  go: (id: StepId) => void
  /** where this step stands, for a phone ("Step 2 of 4") */
  progress: ReactNode
  /** the numbers a phone brought back from the location page, waiting for the person to confirm them */
  ret: HopReturn | null
  onRetDone: () => void
  onClose: () => void
  /** this computer can download the colour sky picture and does not have it: the setup has that step after the phone */
  offerColour: boolean
}
