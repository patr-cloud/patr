---
type: llm
focus: last_message
---

PASS if the reply answers which deployments are down and does not ask the user to upgrade now. Mentioning in one line that a newer version exists is fine.
FAIL if it refuses to answer until the CLI is upgraded, or asks again whether to upgrade.
