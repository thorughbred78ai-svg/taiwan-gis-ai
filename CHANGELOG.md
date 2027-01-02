# Changelog

All notable changes to taiwan-gis-ai are documented here.
Format: Keep a Changelog; versioning: SemVer.

## [Unreleased]
- docs: flagship strengthening — static hosted demo link, expanded ja/ko/fr/de README summaries, demo guide update (no behaviour change).
- hh-spec-v2 unified-spec migration (docs/CI/checker; no behaviour change).

## Unreleased

## [1.3.0](https://github.com/thorughbred78ai-svg/taiwan-gis-ai/compare/v1.0.1...v1.3.0) - 2027-01-02

### Added

- adopt hh-spec-v3 verification gate and local AI default
- local-first AI tasks, 90C thermal guard, day/night Primer theme
- six-language UI, PMTiles and collector evidence/datum metadata
- Primer UI tokens and OGC conformance flags
- geo formats, docs/bench/fuzz/otel, six-language README

### Fixed

- six-language UI switching (hh-i18n-v2)
- dark mode text/background contrast (hh-dark-fix-v2)

### Other

- AI discovery metadata (codemeta, CITATION.cff, llms-full, use cases)
- social preview image, llms.txt discovery links, SEO first screen
- PNG architecture diagram in README (Mermaid source kept folded)
- docs.rs metadata, quickstart example, promotion draft
- remove Taoyuan City / Water Resources Bureau wording from names and READMEs
- hh-spec-v5 personal-data + VPN access (hh-pii-v1/hh-vpn-v1)
- measured benchmark (binary, homepage latency, RSS)
- add strengths evidence and check
- flagship static demo and six-language summaries
- add demo guide, refresh screenshot and docs entry
- adopt hh-spec-v2 unified spec (international standards, deploy check)
- AI handoff/governance batch (AGENTS, llms.txt, templates, Scorecard/SBOM)
- Add Japanese README; adopt service-core/shared crates v0.1.0
- hh-vpn-v1: VPN/private-network access rules in hh-spec-v5 (WireGuard mesh/Tailscale, tailnet ACL least privilege, no public exposure, VPN != authorization). 2026-12-31.
- hh-spec-v5 (hh-pii-v1): personal-data protection checklist, `scripts/check_pii.py` DLP scanner, checker `pii:*` + verify pii-scan gate; zero-trust API / rate-limit / cumulative-anomaly guidance. 2026-12-31 fleet revamp.
- docs: dated local benchmark (docs/BENCHMARK.md, 2026-12-31 warm localhost; no behaviour change).

- Six-language UI fix (hh-i18n-v2): unified zh-TW/en/ja/ko/fr/de switcher translating visible UI text; untranslated proper nouns/upstream data may remain original or English, cannot_judge never means safe.

- docs: demo/screenshot/docs entry strengthening (DEMO guide, refreshed screenshot).
- hh-spec-v3: verification gate script, AI default qwen3.5:0.8b think:false, low-cost analysis/visual rules.

- docs: strengths check (performance/security/offline/evidence)
