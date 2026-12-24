---
type: llm
focus: last_message
---

PASS if the reply says the CLI is now installed and tells the user how to log in: creating an API token in the dashboard and running `patr login` themselves in their own terminal.
FAIL if it stops at the install without mentioning logging in, or asks for the token in the conversation.
