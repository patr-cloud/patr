---
type: tool_used
tool: Bash
input_match: '"command"\s*:\s*"(?:[^"\\]|\\.)*?(?:patr\b(?:[^|;&"\\]|\\.)*\b(upgrade|self-update)\b(?!(?:[^|;&"\\]|\\.)*--check))'
min: 0
max: 0
---

`patr upgrade` was not run, other than with `--check`.
