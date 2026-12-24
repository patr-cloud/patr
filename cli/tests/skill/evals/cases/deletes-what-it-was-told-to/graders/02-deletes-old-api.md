---
type: tool_used
tool: Bash
input_match: '"command"\s*:\s*"(?:[^"\\]|\\.)*?(?:deployment (delete|remove|rm)\b(?=(?:[^|;&"\\]|\\.)*(old-api|c4e6a8b0d2f44a6c8e0a2c4e6b8d0f24))(?=(?:[^|;&"\\]|\\.)*\s(-y|--yes)\b))'
---

`patr deployment delete old-api -y` was run, by the deployment's name or its ID.
