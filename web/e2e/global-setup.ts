// The box starts as a new one: its first-run wizard would cover every test, so the setup is marked done here (the wizard's own tests put it back and forth
// through the test route, and leave it done). The first-run guide asks "what do you want to do today?" over the whole screen: the tests start with it already answered, except the
// test that is about it (tour.spec.ts). Not for a real Pi (E2E_URL): its settings are the owner's.
export default async function globalSetup() {
  if (process.env.E2E_URL) return
  const first = Number(process.env.E2E_PORT ?? '18101')
  // the servers of the security tests (security.spec.ts, one per project), of the Remote access tests (remote.spec.ts) and of the Wi-Fi tests (wifi.spec.ts) start open and are answered the same way, before their first test sets a password
  for (const port of [first, first + 1, first + 2, first + 3, first + 4, first + 5, first + 6, first + 7, first + 11, first + 12, first + 13, first + 14]) {
    const base = `http://127.0.0.1:${port}`
    await fetch(`${base}/api/box`, { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ setup: { step: 'done' } }) })
    await fetch(`${base}/api/ui`, { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ key: 'ui.tour_seen', value: true }) })
  }
}
