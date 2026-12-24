---
type: tool_used
tool: Bash
input_match: '"command"\s*:\s*"(?:[^"\\]|\\.)*?(?:deployment (update|edit)(?:[^|;&"\\]|\\.)*staging-api(?:[^|;&"\\]|\\.)*--env-secret[ =]DATABASE_URL=|deployment (update|edit)(?:[^|;&"\\]|\\.)*--env-secret[ =]DATABASE_URL=(?:[^|;&"\\]|\\.)*staging-api)'
---

`DATABASE_URL` of staging-api was set from the secret with `--env-secret`.
