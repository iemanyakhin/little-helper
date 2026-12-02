## 1. Why a separate tool, not a smarter `shell_run`

Whether a command "only reads" cannot be decided from its text (`python3 -c …`, pipes, `sed -i`). The guarantee must come from the sandbox: `shell_read` runs under a policy in which writing (except its own temp dir) and network are impossible, so the untrusted-content rule has nothing to protect against: there is no channel to exfiltrate through or anything to damage. The model chooses the tool; if it picks `shell_read` for a command that writes, the command fails with a permission error and the model retries with `shell_run`, which asks.

## 2. What `shell_read` can read

Not the whole disk (as `shell_run` can): only OS folders needed to start programs (macOS: `/usr`, `/bin`, `/sbin`, `/System`, `/Library`, `/private/etc`, `/private/var/select`, `/private/var/db/timezone`, `/opt`, `/dev`; Linux: `/usr`, `/bin`, `/sbin`, `/lib*`, `/etc`, `/opt`), the allowed roots and the temp dir. Metadata (`stat`) is allowed everywhere on macOS so path lookups work; contents and directory listings are not. On Linux the sandbox root is empty except these binds (merged-`/usr` symlinks recreated with `--symlink`). The output still reaches the model, so secrets stay denied: secret folders (as for `shell_run`) and secret file names (`.env`, `*.pem`, …). On Linux names are masked by scanning the working folder (at most 20 000 entries): a secret file elsewhere in a root that is not under the working folder stays readable there (known gap, same as `shell_run` before; Seatbelt has no gap).

Mach services stay limited to the two lookups `shell_run` has; `open URL` and AppleScript cannot reach other apps (checked: `open https://…` fails inside the profile).

## 3. Limits

20 s wall clock (process group killed), `ulimit -t 20`, `ulimit -f` 64 MiB (an unpacked archive member in `$TMPDIR`), 16 KiB per stream (the tool result is cut to 32 KiB anyway). Limits are set by a wrapper `sh -c 'ulimit …; exec /bin/sh -c "$1"' sh <command>`: the command is passed as an argument, never re-quoted.

## 4. Approval reason

`approval_requested.reason` is a localized sentence (catalog keys `approval.reason.untrusted`, `approval.reason.project_shell_read`; `ui.language`). It is set only when the call would not otherwise ask: the untrusted rule while `allow_thread` is in force for the tool, or a policy that makes a `read` tool ask. Additive field: old clients ignore it.

## 5. Project policies

`policy.shell_read: ask` makes `shell_read` an approval-requiring call (like a `write` tool: `allow_thread` works, the untrusted rule does not apply because it is still `read`). It is evaluated by `Tool::asks_in` before execution; read batches containing such a call run sequentially. The project is found from the working folder (nearest `.lh/project.yaml` up to the root that contains it), not from the thread's linked project, because the folder is where the command runs. Policies only tighten, since a cloned project's manifest is untrusted.
