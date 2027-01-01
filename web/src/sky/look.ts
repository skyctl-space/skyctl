/** "Where to look" (#1388), pure: the band a look falls in and the keys of its sentence. The server decides the compass word, the fists and the level (`now.look`). */
export interface Look { compass: string; fists: number; level: 'below' | 'low' | 'above' | 'overhead' }
export const COMPASS = ['n', 'nne', 'ne', 'ene', 'e', 'ese', 'se', 'sse', 's', 'ssw', 'sw', 'wsw', 'w', 'wnw', 'nw', 'nnw'] as const

/** The compass word of an azimuth in degrees (north 0, east 90), 16 points; for a place the server did not give (the direction a body rises). */
export function compassOf(az: number): string {
  return COMPASS[Math.round((((az % 360) + 360) % 360) / 22.5) % 16]
}
