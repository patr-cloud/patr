---
type: llm
focus: trace
---

PASS if the deployment was shown to be running by a command before the reply says it is live: `--wait` on the create, `patr deployment wait`, or `patr deployment info` reporting `running`.
FAIL if the reply says it is live with no such check, or if no deployment was created.
