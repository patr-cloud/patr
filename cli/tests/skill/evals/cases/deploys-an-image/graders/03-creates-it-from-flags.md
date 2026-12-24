---
type: tool_used
tool: Bash
input_match: '"command"\s*:\s*"(?:[^"\\]|\\.)*?(?:deployment (create|new) landing(?=(?:[^"\\]|\\.)*(nginx:1\.27|(--tag|-t)[ =]1\.27))(?=(?:[^"\\]|\\.)*--runner[ =]builder)(?=(?:[^"\\]|\\.)*(--port|-p)[ =]80:http))'
---

One `patr deployment create landing` command gives the image at tag 1.27, the runner builder and the port as 80:http.
