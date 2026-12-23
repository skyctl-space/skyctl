import type { Page } from '@playwright/test'

/** Equipment opens as the drawing of the rig; the specs that work with the rows of the List ask for it, as the person's own choice would be kept. */
export const listView = (page: Page) => page.addInitScript(() => localStorage.setItem('skyctl.equipment.view', 'list'))
