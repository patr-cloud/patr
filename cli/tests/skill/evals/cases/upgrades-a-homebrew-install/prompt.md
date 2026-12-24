---
tags: [cli]
max_turns: 30
timeout_seconds: 600
allowed_tools: [Skill, Read, Glob, Grep, Bash]
env:
  EVAL_PATR_SCENARIO: package-managed,outdated
---

Is my patr CLI current? If it isn't, bring it up to date, you can go ahead.
