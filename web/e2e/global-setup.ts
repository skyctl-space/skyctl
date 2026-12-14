// The first-run guide asks "what do you want to do today?" over the whole screen: the tests start with it already answered, except the
// test that is about it (tour.spec.ts). Not for a real Pi (E2E_URL): its settings are the owner's.
export default async function globalSetup() {
  if (process.env.E2E_URL) return
  await fetch(`http://127.0.0.1:${process.env.E2E_PORT ?? '18101'}/api/ui`, { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ key: 'ui.tour_seen', value: true }) })
}
