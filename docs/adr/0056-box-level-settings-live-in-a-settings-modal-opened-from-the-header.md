# 0056. Box-level settings live in a Settings modal opened from the header's gear; More keeps the imaging session

- Status: Accepted (simulators and browser tests only; no real phone has held the sheet, the hash route in a Home Screen app and the 40 px header buttons are untried)
- Date: 2026-12-14
- Design: the Settings modal design of 2026-12-14 and its mockups (owner's decisions at the end of that document)
- Supersedes in part: the `Header` row of [ui-guidelines.md](../project/ui-guidelines.md) ("No settings"). Nothing in [0021](0021-use-profiles.md), [0022](0022-fixed-view-and-overlay-chips.md) or [0046](0046-cards-float-over-the-page-with-a-left-handle.md): a Settings dialog is a dialog (in front of the cards, behind the tour), and it never moves the page.

## Context

The More tab had twelve rows in four groups and kept growing (security, the box itself and remote access were next). Half of them describe the box (where it saves, its place, who may use it), not the imaging session. A deep-sky UI is coming and will share those and add its own, but it will not share Stacking or Eclipse. A header row of the UI guidelines said "No settings", which was true while everything lived in More.

## Decision

1. **A gear in the header**, after the theme button and before Hide controls (which stays last), opens **Settings**: a full-screen sheet of two levels on a phone (the list of sections, then one section's page with a back arrow), a dialog of about 880 x 600 with the list at its left on a tablet or a desktop. The break is the rail's (699 px); a phone on its side is a phone. The gear is an icon at every width; its name for a screen reader is `Settings`.
2. **The route is the hash**: `#settings`, `#settings/<section>`, `#settings/<section>/<task>`. Opening pushes one entry; on a phone the step from the list to a page pushes a second; a change of section on a wide screen replaces the entry. The number of entries a visit pushed is kept in `history.state`, so closing (X, Escape, a scrim tap) goes back exactly that far, and a link opened cold only has its hash removed. The browser's Back closes it. An id nobody registered opens the list and says nothing. One function, `openSettings(id, task?)`, is every deep link.
3. **Sections are registered by name** (`web/src/boxsettings/registry.ts`): `registerSection({id, title, icon, group, order, scope, summary, when, safeDuringRecording, danger, keywords, minRole, attention, render})`. The shell (`SettingsShell`: the dialog, the list, the hash, the Recording bar, focus) names no section and has no solar assumption; the solar UI registers its own (`sections.tsx`), a deep-sky UI registers its own later, and a registration with the same `id` replaces a shared section. `when` returns `show`, `hide` (hardware or mode: Power is absent where the machine has nothing to show, the one exception of [0021](0021-use-profiles.md) that More already had) or `{grey: reason}` (a role). `scope: 'device'` marks a page that is kept on this phone (Language) and says so.
4. **What moved**: Box, Security, Language, Site and clock, Storage, Power and computer, Advanced and Help and records (Send diagnostics, Session log, Folder names, Version and acknowledgements, and an "On this phone" block with the Auto-Lock tip). **What stayed in More**: the Ready card, Optical setup, Stacking, Plate solving, Eclipse and Sequences. The Guides and glossary row is gone (the `?` opens the guides). The moved components are the same code; a section wraps one. Old More ids (`site`, `storage`, `power`, `advanced`, `buffer`, `startup`, `foldernames`, `sessionlog`, `diagnostics`, `about`, `language`) are forwarded to Settings and never an error; a remembered `ui.more_open` that names one is dropped, so More never opens Settings by itself. A one-time note in More says where things went (`ui.settings_note_seen`, for two releases).
5. **During a recording the gear opens.** A control that would disturb a recording is greyed with its reason written under it, with `aria-describedby`, as everywhere ([0021](0021-use-profiles.md)); a section that has such controls shows a padlock in the list; a red Recording bar with a Stop that asks once is pinned at the top of the sheet. Security (when it exists), Language and Help keep working.
6. **The dialog is a `Modal`**: focus moves to its title, Tab stays inside, Escape closes one layer at a time (a task, then Settings), the page behind is `inert`, focus returns to what opened it (the gear when that is gone). It sits in front of the floating cards and behind the tour (the tour's own dim replaces the scrim, and a tour step may open a section with its `settings` key and closes it when the step is left). The live view is never paused or unmounted. A deep link does not leave Hide controls; Files and Settings are never open together.
7. **One badge, one meaning**: a dot on the gear and the Security row means "security needs attention", nothing else. The hook is `attention(ctx)` on a section; nothing registers one yet, because no API says whether a password is set (the box is configured by an environment variable). Updates, storage, battery and every notice keep their own places.
8. **The header** has five buttons after the name: `?`, Files, theme, gear, Hide controls. Up to 480 px (portrait) they are 40 px icons without words (the rule of #334 for 370 px, extended); at 340 px or less the wordmark's text goes as well (the `h1` stays for screen readers). The language switch left the header: Language is a section, and the first-run buttons stay.
9. Search is not built (the registry stores `keywords`). Remote access is not shown until it exists.

## Alternatives considered

- **Keep everything in More, with a better grouping.** Does not give a deep-sky UI a place to share, and the box-level items stay mixed with session items.
- **A tab.** The tab bar is the order of a session; Settings is not a step of it.
- **A page route outside the app.** The page is one static page that must keep the live view and the recording state; a dialog over it keeps both.
- **A tall sheet that leaves the picture visible on a phone.** Costs room the list needs; the pinned Recording bar gives the one piece of the picture a person needs in Settings.
- **44 px header buttons with the wordmark gone below 400 px.** Loses the name on the commonest phone width; 40 px was already accepted in #334.
- **Hard-coding the sections in the shell.** A deep-sky UI would have to fork it.

## Consequences

- More is a card and five rows; the header carries a sixth control within the fixed collapse order (camera line, Online, the words on Files and Hide controls, the wordmark's text), and no control ever disappears at 320 px.
- The tour gains a `settings` step key and an anchor `settings-gear`; `more-site`, `more-storage`, `more-power`, `more-advanced`, `more-diagnostics`, `more-guides` and `more-foldernames` no longer exist (`settings-help` replaces the last).
- `window.rustflareSettings.registerSection` is the name a later UI (or a browser test) uses to register a section.
- Security and the box's name and mode are placeholders until the security stage: Box shows the mode and the version read-only, Security explains how the password is set today and links to the guide; no endpoint was added.
- Not decided: whether Theme moves here (it stays in the header); observers and controllers (the registry's `minRole` and `grey` are there, nothing sets a role yet).
