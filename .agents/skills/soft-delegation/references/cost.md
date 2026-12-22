# When a hand-off pays

Measured in December 2026 from the token counters of 103 Codex sessions of one user, at API list prices. On a
subscription the prices stand for the share of the quota. Medians per step (one model
call, whatever number of tools it starts):

| Role | Conversation | New input | Output | Cost of one step |
| --- | --- | --- | --- | --- |
| Lead on GPT-6.3-Astra | 128,000 tokens | 3,100 | 260 | $0.087 |
| Subagent on GPT-6.2-Sol, its start included | 40,000 tokens | 3,400 | 290 | $0.014 |

A hand-off costs the lead about 4 steps (snapshot, start, wait, check), as in a live run on Codex. The brief is written
in the start step, but it is longer than the average output, so its text is added: up to 1,000 tokens, $0.04 on Astra
and $0.02 on Opus. Work of N steps is cheaper as a hand-off when `N x lead > 4 x lead + brief + N x helper`:

| Lead | Cost of one step | Cheaper from |
| --- | --- | --- |
| Astra, 128,000 tokens | $0.087 | 6 steps |
| Astra, 50,000 tokens | $0.054 (calculated) | 7 steps |
| Claude Opus 5.5 with a Sonnet 5.5 helper, 128,000 tokens | $0.043 (calculated) | 7 steps |

The skill uses 8, which leaves room for one correction. At 20 steps on Astra the work costs about $1.74 here and
$0.67 handed off. This is a calculation from averages, not a measured saving on equal tasks.

Prices per million tokens (input, cached input, output): Astra 6.3 $8, $0.40, $40; Sol 6.2 $2, $0.10, $10; Opus 5.5
$4, $0.20, $20; Sonnet 5.5 $2, $0.10, $10. With a lead that costs about the same as the helper a hand-off saves
nothing. It can still save time when helpers run in parallel.

To check it on your project, compare a few similar tasks with and without a hand-off: total cost of the lead and
its subagents, wall time, and how often the lead had to correct the result.
