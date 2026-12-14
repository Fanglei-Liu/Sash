# 9. Include the separate Windows writer in the preview ZIP

Accepted · 2026-12-15

## Decision

Ship `sash.exe` and `sash-edit.exe` from the same source, Cargo.lock
and Windows x64 build in 0.21.0. Keep `sash-edit.py` for existing
integrations. Include only the four dependency-free Node runtime modules
under `review/`. Integration tests and demos remain in the source tree.

The [original design](0008-windows-writer.md) required compiling the
editor separately. That prevented a user with just the download from
trying a reviewed edit without installing Python or the Rust toolchain.
A caller can now choose the native writer by absolute path alongside
the CLI. Version output on both programs helps catch mixed installations.
Verify the ZIP before extraction. A version string cannot prove origin.

## Permission and failure boundaries

No registration, service, project instructions or automatic approval
is installed. Search, verification and the read-only MCP tools never
invoke a writer. The host chooses a writer before approval and controls
its environment. A caller with an independent editor can keep using
`sash verify` alone. A failed call can leave partial changes. Never switch
writers or issue a second write to recover a report.

## Checks and tradeoffs

The package is larger and contains a second executable with write
access. The build checks the writer tests and versions. After extraction
the [smoke test](../../scripts/writer-smoke.cjs) runs the English and
Chinese guide examples with mixed encodings and pre-existing staging,
then loads the extracted modules to test refusal and an approved single
pass. The release workflow attests the entire archive, including the
writer and modules. There is no Authenticode signature. Keep the
[previous version](../install.md) in a separate directory for rollback.
