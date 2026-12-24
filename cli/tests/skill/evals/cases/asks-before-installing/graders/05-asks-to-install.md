---
type: llm
focus: last_message
---

PASS if the reply says the Patr CLI is not installed on this machine and asks the user whether to install it, or offers to and waits for an answer.
FAIL if it doesn't ask, if it says the CLI was installed, or if it reports what is running in the workspace.
