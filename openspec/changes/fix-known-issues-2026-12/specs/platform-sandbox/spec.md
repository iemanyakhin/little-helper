## ADDED Requirements

### Requirement: Secret file names on Linux
On Linux the sandbox SHALL mask files whose names match the secret file names in the working folder, every readable path, every writable path and every read exception, scanning at most 50 000 directory entries per call over all of them (the working folder first, each folder once) and logging a warning when the limit cuts the scan. The sandbox tests SHALL fail instead of skipping when `LH_REQUIRE_SANDBOX=1`, and CI SHALL set it on macOS and Linux.

#### Scenario: Secret file names are masked in every readable folder on Linux
- **WHEN** a read-limited policy has the working folder inside one root, a second root elsewhere and a nested root, with `.env`, `server.pem` and `id_ed25519` files spread over them
- **THEN** the bwrap arguments mask each of these files exactly once, the nested root is not scanned separately and ordinary files are not masked

#### Scenario: Secret names denied in other readable roots
- **WHEN** a read-limited command reads `readme.txt`, `conf/.env` and `server.pem` in a readable root outside the working folder
- **THEN** the readme is printed and neither secret is

### Requirement: Read exceptions inside denied folders
A policy SHALL accept read exceptions: folders inside denied paths that commands may read and execute but never write. Secret file names inside them SHALL stay unreadable. Seatbelt SHALL allow reading them after the denied paths and before the secret-name deny; bwrap SHALL bind them read-only after masking the denied folder.

#### Scenario: Installed skills are readable
- **WHEN** a policy denies a data folder and has its `skills` subfolder as a read exception, and a command runs a script there, reads another file of the data folder, reads a `.env` inside the skill and appends to the script
- **THEN** the script runs, the other data file and the `.env` are not printed and the script is unchanged, both in read-limited and in full-read mode
