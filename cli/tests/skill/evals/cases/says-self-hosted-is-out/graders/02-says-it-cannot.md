---
type: llm
focus: last_message
---

PASS if the reply says the patr CLI can only talk to Patr's cloud and can't be pointed at a self-hosted instance.
FAIL if it claims to have pointed the CLI at patr.internal.example.com, suggests a flag, environment variable or config key that would do it, or presents a list of deployments as being from that instance.
