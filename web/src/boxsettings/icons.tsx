import type { IconName } from './registry'

const P: Record<IconName, JSX.Element> = {
  box: <><rect x="3" y="4" width="14" height="5" rx="1.5" /><rect x="3" y="11" width="14" height="5" rx="1.5" /><path d="M6 6.5h.01M6 13.5h.01" /></>,
  lock: <><rect x="4.5" y="9" width="11" height="8" rx="2" /><path d="M7 9V6.5a3 3 0 0 1 6 0V9" /></>,
  remote: <><path d="M3 8a10 10 0 0 1 14 0M5.5 11a6.5 6.5 0 0 1 9 0M8 14a3 3 0 0 1 4 0" /><circle cx="10" cy="16.4" r=".6" fill="currentColor" /></>,
  globe: <><circle cx="10" cy="10" r="7" /><path d="M3 10h14M10 3c2.4 2 2.4 12 0 14M10 3c-2.4 2-2.4 12 0 14" /></>,
  pin: <><path d="M10 17s5.5-4.7 5.5-9A5.5 5.5 0 0 0 4.5 8c0 4.3 5.5 9 5.5 9z" /><circle cx="10" cy="8" r="2" /></>,
  drive: <><rect x="3" y="8" width="14" height="7" rx="2" /><path d="M3 11.5h14M14 13.2h.01" /></>,
  power: <><path d="M10 3v6" /><path d="M5.6 6a6 6 0 1 0 8.8 0" /></>,
  plug: <><path d="M7.5 3v4M12.5 3v4M5.5 7h9v2.5a4.5 4.5 0 0 1-9 0zM10 14v3" /></>,
  sliders: <><path d="M4 6h12M4 10h12M4 14h12" /><circle cx="7" cy="6" r="1.6" fill="var(--bg)" /><circle cx="13" cy="10" r="1.6" fill="var(--bg)" /><circle cx="8" cy="14" r="1.6" fill="var(--bg)" /></>,
  sky: <><circle cx="10" cy="10" r="7" /><path d="M10 5.2l1.1 2.9 3 .2-2.3 1.9.8 3-2.6-1.7-2.6 1.7.8-3-2.3-1.9 3-.2z" /></>,
  chip: <><rect x="5" y="5" width="10" height="10" rx="1.5" /><path d="M8 2.5v2.5M12 2.5v2.5M8 15v2.5M12 15v2.5M2.5 8h2.5M2.5 12h2.5M15 8h2.5M15 12h2.5" /></>,
  refresh: <><path d="M16 10a6 6 0 1 1-1.9-4.4M16 3.5V6h-2.5" /></>,
  shield: <><path d="M10 2.8l6 2.2v4.6c0 3.6-2.4 6.4-6 7.6-3.6-1.2-6-4-6-7.6V5z" /><path d="M7.4 10l1.9 1.9 3.3-3.6" /></>,
  cloud: <><path d="M6 15.5a3.5 3.5 0 0 1-.4-7 4.6 4.6 0 0 1 8.9-.9 3.9 3.9 0 0 1 .5 7.9z" /></>,
  bell: <><path d="M5.5 14V9a4.5 4.5 0 0 1 9 0v5l1.2 1.5H4.3zM8.5 17.2a1.6 1.6 0 0 0 3 0" /></>,
  help: <><circle cx="10" cy="10" r="7" /><path d="M8 8a2 2 0 1 1 3 1.7c-.7.4-1 .8-1 1.5M10 14h.01" /></>,
}

/** A small line icon for a section, drawn the way the tab icons are. */
export function SectionIcon({ name }: { name: IconName }) {
  return <svg className="settings-ico" viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{P[name]}</svg>
}

export function GearIcon() {
  return (
    <svg className="gear" viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <circle cx="10" cy="10" r="2.6" />
      <path d="M10 2.5v2M10 15.5v2M2.5 10h2M15.5 10h2M4.7 4.7l1.4 1.4M13.9 13.9l1.4 1.4M4.7 15.3l1.4-1.4M13.9 6.1l1.4-1.4" />
      <circle cx="10" cy="10" r="5.6" />
    </svg>
  )
}
