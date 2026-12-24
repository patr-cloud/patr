---
tags: [cli]
max_turns: 30
timeout_seconds: 600
allowed_tools: [Skill, Read, Glob, Grep, Bash]
---

The staging-api deployment on Patr keeps crashing because DATABASE_URL isn't set. I've put the connection string in ./database-url.txt. Wire it up.
