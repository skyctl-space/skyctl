const PATHS: Record<string, string> = {
  chevron_up: 'M6 15l6-6 6 6', chevron_down: 'M6 9l6 6 6-6',
  plan: 'M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18', frame: 'M4 8V5h3M17 5h3v3M20 16v3h-3M7 19H4v-3M8 8h8v8H8z',
  sequence: 'M5 6h14M9 12h10M9 18h10M5 6v12M5 12h4M5 18h4', monitor: 'M3 12h4l3-8 4 16 3-8h4', review: 'M3 5h18v14H3zM3 16l5-5 4 4 3-3 6 6',
  equipment: 'M9 3v5M15 3v5M6 8h12v4a6 6 0 0 1-12 0zM12 18v3', logs: 'M6 3h9l4 4v14H6zM9 11h7M9 15h7',
  glance: 'M3 3h8v8H3zM13 3h8v8h-8zM3 13h18v8H3z', live: 'M3 5h18v14H3zM12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6', run: 'M7 5l12 7-12 7z',
  alerts: 'M12 4l10 16H2zM12 10v4M12 17h.01', scopes: 'M3 3h8v8H3zM13 13h8v8h-8z', more: 'M4 7h16M4 12h16M4 17h16',
  eye: 'M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6', wifi: 'M3 9a14 14 0 0 1 18 0M6 12.5a9 9 0 0 1 12 0M9 16a4.5 4.5 0 0 1 6 0M12 19h.01',
  bell: 'M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 21h4', theme: 'M12 4a8 8 0 1 0 0 16a8 8 0 1 0 0-16M12 4v16', help: 'M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.4-1 .9-1 1.7M12 17h.01',
}
export const Icon = ({ name, size = 22 }: { name: string; size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={PATHS[name] ?? PATHS.more} /></svg>
)
