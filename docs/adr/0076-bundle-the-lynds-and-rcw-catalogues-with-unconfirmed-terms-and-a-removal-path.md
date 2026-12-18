# 0076. Bundle Lynds' dark nebulae and the RCW emission regions, their terms not confirmed, with a removal path

- Status: Accepted (by the owner, 2026-12-18)
- Date: 2026-12-18

## Context

The owner asked for the Lynds Catalogue of Dark Nebulae (LDN, 1962) and the Rodgers, Campbell and Whiteoak H-alpha emission regions (RCW, 1960) on the sky map and in search, next to the Caldwell list (which OpenNGC already carries). The only machine-readable sources are the CDS VizieR tables VII/7A (1,791 numbered records) and VII/216 (181 records). Their ReadMes (read on the CfA VizieR mirror on 2026-12-18, the CDS site being down) state **no licence and no copyright**; the only terms are credit notes, and CDS itself says VizieR grants no licence and that reuse depends on each catalogue's origin. The RCW electronic version was prepared by a volunteer from a paper whose copyright the Royal Astronomical Society holds; the LDN table comes from an AAS journal paper. skyview excluded the Yale Bright Star Catalogue for exactly this reason (no stated terms), and [ADR 0075](0075-ship-the-dss2-colour-sky-tiles-non-commercial-with-a-removal-path.md) is the earlier case of shipping data whose terms matter if the package is ever sold.

The owner decided on 2026-12-18 to bundle both, holding that they are old, published catalogues listed in books. **Nobody has confirmed that in writing**, and this ADR does not say that the data is in the public domain.

## Decision

- The pack carries the two catalogues as **a file of their own** (`objects-nebulae.svo`, role `objects`, `spdx: LicenseRef-Terms-Unconfirmed`, its own licence text `licenses/NOTICE-DATA-ldn-rcw.txt`), never merged into OpenNGC's share-alike file. The box reads every file with the role `objects`.
- The credit names the original papers (Lynds 1962, ApJS 7, 1; Rodgers, Campbell and Whiteoak 1960, MNRAS 121, 103) and says that the tables were obtained from the CDS VizieR catalogues VII/7A and VII/216 (fetched from the CfA mirror). It is in NOTICE.md and in More > About (`about.skyview`), and it says "terms not confirmed".
- A courtesy question to CDS is drafted in skyview's `docs/cds-question-draft.md`; nothing waits for the answer.
- Only what the catalogues give is carried: a position (B1950 moved to J2000), a size (LDN: the diameter of the circle of the catalogued area; RCW: the two axes), the LDN's opacity class, cross-references as names. No magnitude, no angle.

## Removal path

Before any commercial use, or any sale of the package or of a box that carries the pack, either get the status confirmed or take the file out: build the pack without `objects-nebulae.svo` (one file of the skyview packer's output, one entry of `vendor/sky-pack-manifest.json`, one line of NOTICE.md and of `about.skyview`). Search, the card and Tonight work without it; Caldwell and everything from OpenNGC stay.

## Alternatives considered

- Leave them out until CDS answers: the owner chose to go on; the answer may never come.
- An optional file a build can omit: the owner asked for no split; the file is still separate, so a later removal is one file.
- Merge them into `objects.svo`: that file is CC BY-SA 4.0 and names only its own source; mixing data of unknown terms into it would blur both.

## Consequences

Every redistribution of the pack carries this unconfirmed status, as it carries the non-commercial star and picture files. The review that comes before any sale (ADR 0075's removal path) has one more item on it.
