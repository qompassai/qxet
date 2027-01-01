# Touch map — ai-mcp-mcp-skill-over-mcp-async-operate-qxet

What this skill touches across the estate, extracted from the
bundle's own text. Paths use $-variable form wherever a variable
form exists (path-variable convention, 2026-12-20) and are
machine-named (hatch / primo) where a concrete path remains.

mcp_servers:
  - qxet
mcp_tools:
  - selftest
  - store_gc
  - store_get
  - store_init
  - store_list
  - store_put
  - store_verify
binaries:
  - none named in the bundle text
paths_read:
  - $XDG_CONFIG_HOME/ (machine: per-machine binding)
paths_written:
  - $HOME/.GH/Qompass/qxet (machine: hatch or primo (mirror trees exist on both))
processes_services:
  - loopback service on port 8735 (as named in bundle text)
sibling_skills:
  - none named in the bundle text
external_services:
  - none named in the bundle text

provenance:
  generated_from: bundle text (text-extracted)
  sources: SKILL.md, skill.yaml
  date: 2026-12-20
  verification: pending batch spot-verification
