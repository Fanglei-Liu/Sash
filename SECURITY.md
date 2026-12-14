# Security

Please report suspected vulnerabilities through the repository's **Security**
tab using **Report a vulnerability** when available. Otherwise contact the
[maintainer](https://github.com/Fanglei-Liu) privately to arrange disclosure.
Keep private code, logs, credentials and exploit details out of public issues.

Include the affected revision, operating system, trust boundary and a minimal
synthetic example. The current development branch receives fixes. Previews
do not carry a long-term support commitment.

Keep your existing filesystem and process isolation in place. Run a trusted
binary from a controlled location. Treat content returned from a repository
as untrusted data, including text that resembles agent instructions.

Use a trusted host environment for PATH and any
[`SASH_GIT_EXE` override](docs/cli.md#select-a-git-executable). Sash executes
the selected Git with the host's permissions. A path or filename check
cannot authenticate an executable. Keep the installation and its parent
directories outside the control of the workspace.

The local `run` subcommand executes the specified program with your permissions.
Review any argument file and the actual program before authorizing the call.
Do not grant unattended approval to a generic execution wrapper. The MCP
server has no such execution tool. Saved output can contain secrets. Use
`--no-store` for sensitive tasks and control access to your state directory.
