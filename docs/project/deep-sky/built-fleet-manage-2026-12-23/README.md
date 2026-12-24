# Built: managing another scope (Manage), against mockups 11 to 14

Built screens at 1180 x 820 from the browser test (`web/e2e/fleet.spec.ts`, two simulator servers), beside [the mockups](../multiscope/README.md). Simulators only.

| Mockup | Built |
|---|---|
| [11](../multiscope/shots/11-manage-pairing-1.png) | ![pairing](manage-pairing.png) |
| [12](../multiscope/shots/12-one-targets-1.png) | ![targets](manage-targets.png) |
| [13](../multiscope/shots/13-one-night-1.png) | ![start](manage-start-ask.png) |
| [14](../multiscope/shots/14-one-monitor-1.png) | ![side by side](manage-side-by-side.png) ![running](manage-running.png) |
| (on the other box) | ![started from](manage-started-on-b.png) |

## Differences (open, for the owner)

The views across scopes (both nights on one axis, side by side, the all-scopes strip, *Add to the other scope's night*) were built after this: [built-fleet-views-2026-12-24](../built-fleet-views-2026-12-24/README.md).

* Switching to a managed scope loads the page again (same screen), so that nothing read from one box can be shown or sent as another's.
* Monitor (14): a pane has Pause, Skip and Stop motion (Resume where paused), no More; One shows the same pane, not the box's own Monitor panels (graphs, filmstrip).
* Mount, rotator, last solve, live view, files and uploads panels are not drawn for a managed scope; Equipment and Logs are greyed and offer *Open*.
* The status bar says only that the page works on the other box; its notices are on that box's page.
* No horizon on a managed box's map or object pane: its site is not sent.
* Add a device (11) is a choice in the existing page, not a dialog.
* A phone is unchanged: status only, of this box's page.
