# 1. Separate observations from claims

Accepted · 2026-12-13

## Context

An agent checking a rename can get real matches from a subset of its inputs.
The process exit code alone cannot tell the agent whether a negative claim is
safe. Reading a saved page and checking today's files answer different questions.

## Decision

* Report the requested scope, known hits, gaps in coverage and display limits independently.
* A counterexample refutes an absence claim even if some inputs were unreadable.
* Require complete, nonempty coverage to confirm absence. Treat a narrowed scope
  or an ambiguous read as unresolved.
* Preserve evidence from one observation. A verification takes a new observation,
  reusing the query and looking for scope changes.
* Keep literal text claims narrow. They do not establish behavioral equivalence.

## Consequences

A verifier may decline to give a definitive answer. Track that rate alongside
false successes. Tests must also cover fully readable inputs where an answer
is required. Performance comparisons include retrievals and repeat calls.

See [decision 2](0002-search-coverage.md) for the file selection and decoding
rules that make the same query reproducible across the CLI and MCP.
