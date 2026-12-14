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

The optional [Windows and Python editors](docs/edit-host.md) **write files**.
Keep both executables, the Node.js modules, script, interpreter, Git and
saved state outside workspace control. Use trusted absolute paths, an
isolated interpreter for Python and a filesystem sandbox. Neither a saved
ID nor an editor preview grants permission. Supply approval callbacks
only from trusted application code. Choose one editor before approval.
Never replay a failed or interrupted edit with another writer.
Approve each exact invocation after reviewing the search, paths,
counts and exceptions. Do not use the host around concurrent writers or
without a recoverable copy of the original working files. Writes are in
place and an interruption can leave a partial edit.
