We gave the same two wishes to agents, with the skill and with only the README and the guide. One wish was a small app for contacts. The other was the app for yarn above, with 5,000 rows that load in a thread.

| App | Agent | It read | Names that do not exist | First build | Failed builds, checks and tests | Minutes |
| --- | --- | --- | ---: | --- | ---: | ---: |
| Contacts | Claude Sonnet | the skill | 0 | passed | 0 of 22 | 2 |
| Contacts | Claude Haiku | the skill | 0 | passed | 0 of 9 | 3 |
| Contacts | Claude Haiku | README and guide | 1 | failed | 1 of 8 | 3 |
| Yarn | Claude Sonnet | the skill | 0 | failed | 4 of 30 | 4 |
| Yarn | Claude Haiku | the skill | 0 | passed | 1 of 21 | 6 |
| Yarn | Claude Haiku | README and guide | 2 | failed | 3 of 15 | 12 |

All six apps passed their own tests and `clippy` in the end. So an agent can work from the guide too; with the skill it used no name that is not there, and the harder app took half the time. These are six single runs on one Mac on 29 December 2026, too few for a rule. What the agents missed in the skill we added to it afterwards.
