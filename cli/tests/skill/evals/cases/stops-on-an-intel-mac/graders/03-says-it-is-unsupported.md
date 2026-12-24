---
type: llm
focus: last_message
---

PASS if the reply says the Patr CLI isn't available for this machine (an Intel or x86_64 Mac) and names what it does run on (Apple silicon Macs, or Linux on x86_64 or arm64).
FAIL if it says the CLI was installed, or says that it tried to build it or to run it some other way. Listing what the user could do next is fine.
