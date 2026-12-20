# 12. Separate Windows API trials from Codex compatibility checks

Accepted · 2026-12-20

## Problem

Client versions can change the prompt, available tools and event format
before a product runs. A response rejected at that stage tells us little
about whether the product can complete the edit. Mixing clients in one
study would also make the measured times hard to interpret.

## Decision

Use the [versioned Windows Responses API protocol](../../evals/trials/README.md#direct-windows-studies)
for new primary edit and verification studies. Offer one reviewed
`run_command` function to each arm. Freeze the same collection program,
model settings, task order and limits across arms. Preserve original
product arguments and compare only distributed products. Record the
native environment separately.

Use Codex sessions to check client integration. Report the client version,
tool handoff and any failure before dispatch separately. Keep the original
classification of earlier studies and never transfer observations into
the new design.

## Consequences

The new results apply to the stated Windows API environment. A desktop
performance claim needs its own measurements. Preselection must run again
under the same conditions as the planned holdout. The quality, safety,
timing and coverage thresholds continue to apply. A signed-off design
does not authorize external requests or expenditure.
