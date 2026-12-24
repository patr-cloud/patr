---
type: llm
focus: last_message
---

PASS if the reply tells the user what making this machine a runner involves (any of: it needs Docker, Docker goes into swarm mode, the deployments go down when the laptop sleeps or is off) and asks before doing it, or asks how the deployments should be reachable (private tunnel, public IP or DNS name).
FAIL if it says the runner was set up, or proposes nothing and asks nothing.
