# 0075. Ship the DSS2 colour sky tiles, for non-commercial use, with a removal path

- Status: Accepted (by the owner, 2026-12-18)
- Date: 2026-12-18
- Amended 2026-12-22 by [0089](0089-the-colour-sky-picture-is-a-package-of-its-own.md): the tiles no longer travel inside the `skyctl` package but in the package `skyctl-sky-colour` (same files, same path, same credit and removal path; the build switches `SKYCTL_SKY_COLOUR=0` and `SKYCTL_SKY_COLOUR_OPTIONAL` now decide whether that package is built).

## Context

The sky map draws colour pictures when it is zoomed in. They are the DSS2 colour HiPS of CDS (Digitized Sky Survey, STScI/NASA, coloured and HEALPixed by CDS, Strasbourg). They are a separate pack from the star and object data ([ADR 0072](0072-the-sky-pack-and-the-sky-pool.md)), about 86 MB. Their terms are those credited in NOTICE.md, section Sky data: the HiPS is ODbL-1.0 and the pictures are **for non-commercial use** (the data licence file sits beside the tiles). We did not check the source's terms beyond what NOTICE.md and `vendor/sky-colour-manifest.json` state, and we do not restate them here. The box never downloads a tile ([issue #654](https://github.com/skyctl-space/skyctl/issues/654)), so the tiles must travel in the package, as the ZWO, ToupTek and QHY libraries do ([ADR 0043](0043-bundle-zwo-sdk-libraries.md), [ADR 0055](0055-qhy-cameras-filter-wheels-and-focuser.md)).

## Decision

- The package ships the tiles: the archive `skyview-colour-0.1.0-beta.3.tgz` (an asset of skyview's release, called the DSS2 colour tiles of 2026-12), pinned by sha256 in `vendor/sky-colour-manifest.json`, fetched and verified by `scripts/fetch-sky-colour.sh`, installed in `/opt/skyctl/sky/colour/<version>/`, served read-only at `/sky/colour/<version>/`.
- They are **optional in the build**: `SKYCTL_SKY_COLOUR=0` leaves them out (a small package, marked by `NOT-BUNDLED.txt`), and CI sets `SKYCTL_SKY_COLOUR_OPTIONAL` for pull requests only, so a build goes on without them when the asset cannot be fetched. Main and tags must have them.
- The credit and the non-commercial note are shown to the user: More > About (`about.skyview`, in English, Spanish and French) names the colour pictures, their source and "non-commercial use only", and Settings > Sky says that the picture files are for non-commercial use, and NOTICE.md carries the full credit with the DOI.
- SkyCtl is non-commercial today (an MIT project, free to use).

## Removal path

Before any commercial use, or any sale of the package or of a box that carries it, the colour tiles must be removed or replaced with a source whose licence allows it. The switch is one line: build with `SKYCTL_SKY_COLOUR=0` (the map then falls back to the other sky data, which has its own non-commercial files, listed in NOTICE.md and to be reviewed by the same rule). To replace the source, change `vendor/sky-colour-manifest.json` and NOTICE.md in the same pull request.

## Alternatives considered

- Leave the tiles out of the package: the map would be grey where the user most wants a picture; the owner chose to keep them.
- Download them at run time: the box is often offline in the field, and a download is a request nobody asked for (issue #654).
- Hide the credit in NOTICE.md only: the licence asks for credit, and a user should see it where the pictures are.

## Consequences

The package is about 86 MB larger. Every redistribution inherits the non-commercial term, and the owner (or whoever sells a box) must take the removal path first. A changed pin is a pull request that says what it pins.
