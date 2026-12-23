# 12. Separate Windows API trials from Codex compatibility checks

Accepted · 2026-12-20

## Problem

Client versions can change the prompt, available tools and event format
before a product runs. A response rejected at that stage tells us little
about whether the product can complete the edit. Mixing clients in one
study would also make the measured times hard to interpret.

Elapsed time can also depend on when an operator replies or reconnects.
Two identical requests can then face different time limits in practice.

## Decision

Use the [Windows Responses API v2 protocol](../../evals/trials/protocol.md#direct-windows-studies)
for new primary edit and verification studies. Offer one reviewed
`run_command` function to each arm. Freeze the same collection program,
model settings, task order and limits across arms. Preserve original
product arguments and compare only distributed products. Record the
native environment separately.

Give every arm 180 seconds of [effective session time](../../evals/trials/protocol.md#effective-session-time).
Record wall time and pause only while the session is blocked on an
operator response or an external reconnection. Keep API latency, automatic
review, tool execution and verification on the clock. Have an independent
reviewer reconstruct each pause from the session events.

Use Codex sessions to check client integration. Report the client version,
tool handoff and any failure before dispatch separately. Keep the original
classification of earlier studies and never transfer observations into
the new design.

## Consequences

The results apply to the stated Windows API environment. A desktop
performance claim needs its own measurements. Keep v1 calibration records
for diagnosis only. Collect fresh v2 observations for preselection and
the holdout under the same conditions. The quality, safety, timing and
coverage thresholds continue to apply. A signed-off design does not
authorize external requests or expenditure.
