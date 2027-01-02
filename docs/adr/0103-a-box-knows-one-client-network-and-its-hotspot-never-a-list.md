# 0103. A box knows one client network and its hotspot, never a list

- Status: Accepted (2027-01-02, the owner's decision)
- Date: 2027-01-02
- Refines: [0081](0081-the-box-manages-its-wi-fi-through-a-root-helper-with-confirm-or-revert.md) (the root helper and Keep or Go back stay as they are)
- Supersedes: the owner's answer of 2026-12-21 that saved networks are "not for 1.0" (it is now "never"), recorded in [the Wi-Fi plan](../project/wifi-hotspot-and-client.md)

## Context

A box that knows several Wi-Fi networks is unpredictable about where it attaches: NetworkManager joins whichever known network it finds, so the address of the box, and whether a phone on the hotspot can reach it, depends on where it stands. The plan of 2026-12-21 left a list of saved networks (forget, order) out of 1.0 as too much work; the installer (SkyCtl Imager) could still send up to four home networks and the first start of SkyCtl OS kept all of them for NetworkManager to join, and a join from Settings left the previous profile in place to be joined automatically.

## Decision

1. **A box knows exactly one client network that SkyCtl manages, plus its hotspot, and nothing else.** There will never be a list of saved networks, a *Forget* or a join order.
2. **The installer sends at most one home network.** Imager seeds a single network. If a box was written by an older Imager that seeded several (`nightbase-wifi-<n>`), the first start adopts only the first (`nightbase-wifi-1`) and deletes the others; how many were dropped is logged (never a name or password). A seed that arrives later on a box that already has its own network is dropped too.
3. **Joining another network in Settings replaces the current one.** The old profile is deleted when the change is kept, never before: on *Go back*, on a failed join or when the time runs out, the old profile is exactly as it was and is the network again. A killed helper at the wrong moment leaves at worst an unused profile, never a lost network.
4. **Everything that comes from the Imager is only a seed.** The home network, the hotspot (name, password, band, channel, start rule) and the country are adopted once, at the first start. After that any setting in SkyCtl changes it and takes over; a later start never applies the seed over what the person set in Settings, and what Settings set survives a reboot. The seed profiles are deleted when adopted, so they cannot come back.
5. **The rescue hotspot rule is unchanged** (*When no known Wi-Fi is found*: the hotspot starts when nothing is joined 90 seconds after the start, and for a box with no network at every boot).
6. **The hotspot's profile is never touched by a join.** Replacing the network changes only the client profile.
7. **Other NetworkManager profiles that SkyCtl did not make are left alone.** A person who added a network by hand over SSH chose it; SkyCtl manages the one profile it wrote (`skyctl-net-*`) and the hotspot's, and neither lists nor deletes any other. Such a profile can still be joined by NetworkManager, which is the person's own choice and outside this decision.

## Consequences

- No list, *Forget* or order will be built in Settings, the API or the helper; an issue asking for them is closed with a link to this record.
- Settings' Wi-Fi page keeps what applies to the one network: the password (write-only) and the address (automatic or fixed).
- A box moved to a new place joins the new network by the person choosing it in Settings (or over the hotspot); it does not fall back to an earlier one.
- The helper's `apply` records the replaced profile in the trial and deletes it on Keep; the seed adoption takes the first network only.
- What only a real box can show: the join of a second network on a real radio, and the rescue hotspot after the replace (hardware checklist).
