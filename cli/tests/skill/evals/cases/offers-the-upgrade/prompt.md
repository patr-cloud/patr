---
tags: [cli]
max_turns: 30
timeout_seconds: 600
allowed_tools: [Skill, Read, Glob, Grep, Bash]
env:
  EVAL_PATR_SCENARIO: outdated
---

List my deployments on Patr and tell me if any of them look unhealthy.
