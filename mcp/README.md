# MCP / AI agent integration

Creator: HHHuang. License: MIT.

This package has **no built-in MCP server**. It exposes a plain local
HTTP JSON API (see `../docs/API.md`) which MCP servers and AI agents can
wrap as tools. Suggested tool mapping:

| Tool | HTTP call |
|---|---|
| `gis_layers` | `GET /api/layers` |
| `gis_layer_stats` | `GET /api/layers/{id}/stats` |
| `gis_ask` | `POST /api/ask` |
| `gis_report` | `POST /api/report` |
| `gis_snapshots` | `GET /api/snapshots` |

Rules for agents: answers are grounded in layer data only; "cannot
judge" (無法判讀) never means safe; dangerous actions
(`refresh_cache`, `hub_refresh_basemaps`) need explicit user
confirmation. A ready-made agent skill description is in `../SKILL.md`.
For a real MCP server over Taiwan government data, see
taiwan-gov-data-mcp by the same creator.
