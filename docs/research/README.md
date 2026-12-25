# Research and design records

These documents record how Maris's design was decided: proposals, investigations, experiments and reviews, each kept as it was reviewed. A banner at the top of a document says when a later decision changed its standing. Nothing here is removed when it is superseded; retired designs and their evidence stay so that the reasons for the current design remain checkable.

Current behaviour is defined by the code and by the canonical documents ([architecture](../architecture.md), [Layer 5](../layers/layer-5-agent.md), [reference](../reference.md), [development](../development.md)), not by these records.

| Document | Date | Standing |
|---|---|---|
| [Repository positioning](repository-positioning.md) | 2026-12-15 | Approved and implemented in the repository's documentation; the three-layer positioning approved the same day refines its wording |
| [Mobile product definition](mobile-product-definition.md) | 2026-12-14 | Enabled on main · [iPhone and TestFlight evidence](../development.md#companion-verification) |
| [Continuity redesign](continuity-redesign.md) ([HTML](continuity-redesign.html)) | 2026-12-09 | Approved and implemented: Runs, Places and Sources replaced Collaboration. Current core design |
| [Collaboration advantage](collaboration-advantage.md) | 2026-12-08 | Research report; its evidence informed the continuity redesign |
| [Multi-peer roadmap](multi-peer-collaboration-roadmap.md) | 2026-12-01 | Partly retired: Stage L (multi-peer Bridge) built and off until its physical checklist passes; Stages C and P removed with Collaboration |
| [Remote Office](remote-office.md) | 2026-12-01 | Not pursued: built on the retired Collaboration core |
| [Remote Office independent review](remote-office-independent-review.md) | 2026-12-01 | Not pursued, as above |
| [Unattended collaboration](unattended-collaboration.md) | 2026-11-25 | Retired; execution profiles, Codex network by folder and notifications were kept for every run |
| [Agent collaboration design](agent-collaboration-links.md) | 2026-11-18 | Retired 2026-12-09; never shipped |
| [WAN reliability and throughput](wan-reliability-throughput.md) | 2026-11-15 | Investigation; adaptive window and liveness implemented; BBRv3 experimental and off by default; low internet throughput still unresolved |

Experiment packages referenced by these records are in [`artifacts/experiments/`](../../artifacts/experiments/).
