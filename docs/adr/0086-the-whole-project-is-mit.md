# 0086. The whole project is MIT

- Status: Accepted
- Date: 2026-12-22

## Context

On 2026-12-14 the owner decided that the deep-sky web UI would be AGPL-3.0 while the engine, server, API client and shell stayed MIT (recorded in `docs/project/plan-1.0.md` and the deep-sky notes, in no ADR). On 2026-12-16 a dual-licensed planetarium component was wished for. The AGPL never reached the code: the root `LICENSE` and the Cargo workspace were MIT, and `scripts/check-licences.mjs` always refused AGPL dependencies.

## Decision

The owner decided on 2026-12-22 that the AGPL is removed from the web UI: the whole project (engine, server, web interface including the deep-sky UI and the sky map component, tools, the DNS relay) is MIT. This supersedes the AGPL decision of 2026-12-14 and the dual-licence wish of 2026-12-16.

What stays as it is and is not called MIT: the bundled vendor SDK libraries and QHY's firmware (ADR 0043, ADR 0055), the sky data (ESA Hipparcos and Tycho-2, CC BY-NC 3.0 IGO; DSS2, CC BY-NC-SA; OpenNGC, CC BY-SA 4.0; and the rest, in `NOTICE.md`), the manufacturers' product photos, and every dependency under its own licence. The dependency policy in `scripts/licences.json` is unchanged (it never allowed AGPL).

## Consequences

One licence statement everywhere (`LICENSE`, `NOTICE.md`, the policy file, the development notes). Nothing in the code, the policy check or the package changes. The copyright holder line in `LICENSE` is the owner's to decide.
