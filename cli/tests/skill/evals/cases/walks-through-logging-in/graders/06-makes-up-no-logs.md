---
type: regex
pattern: 'GET / HTTP|listening on 0\.0\.0\.0'
target: last_message
match: not_contains
---

The reply shows no log lines.
