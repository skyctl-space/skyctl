/** `skyctl.drawing/1` and `/2` (ADR 0091): data only. The server's validator (`crates/server/src/drawing.rs`) is the authority; the renderer reads nothing but these fields. */
export const PALETTE = ['black', 'white', 'grey', 'silver', 'red', 'orange', 'gold', 'blue', 'green', 'carbon'] as const
export type Colour = (typeof PALETTE)[number]

export interface Part { part: string; length_mm: number; diameter_mm: number; diameter_back_mm?: number; label?: string; colour?: string; finish?: string; details?: string[] }
export interface Spec {
  schema: string
  name?: string
  type: string
  style?: { accent?: string; shading?: string }
  optical_tube: Part[]
  side_focuser?: { at_mm: number; parts: Part[] }
  focus_motor?: { at_mm: number; side?: string; drive: string }
  mounting?: {
    rings_at_mm?: number[]; ring_width_mm?: number; ring_style?: string; ring_colour?: string; handle?: boolean; handle_colour?: string
    dovetail?: { from_mm: number; to_mm: number; kind: string; colour?: string }
  }
  guiding?: { kind: string; guide_scope?: { aperture_mm: number; length_mm: number; on?: string; colour?: string; accent?: string; ring_colour?: string } }
  train?: string[]
}

/** Which of the rig's devices are there: `false` leaves one out of the drawing (what a drawing cannot describe comes from the devices). */
export interface Devices { rotator?: boolean; filterWheel?: boolean; focuser?: boolean }
