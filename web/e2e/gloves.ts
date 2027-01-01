// The interface size (docs/project/proposal-interface-size.md) is Automatic on a new device: Standard on a touch screen, Compact with a mouse. The suite was
// written for the size the solar screen always had, Gloves, and keeps testing it: every page starts with Gloves stored on the device, as a person who chose it
// would have (playwright.config.ts gives it to every context, `browser.newContext` included). ui-size.spec.ts is the one spec that looks at the other sizes.
export const SIZE_KEY = 'rf-ui-size'
/** The `storageState` for an origin: Gloves chosen. */
export const glovesState = (origin: string) => ({ cookies: [], origins: [{ origin, localStorage: [{ name: SIZE_KEY, value: 'gloves' }] }] })
/** For a context built by hand with its own options: `{ storageState: glovesFor(baseURL) }`. */
export const glovesFor = (baseURL: string | undefined) => glovesState(new URL(baseURL ?? 'http://127.0.0.1:18101').origin)
