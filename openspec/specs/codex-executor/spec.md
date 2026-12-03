# codex-executor Specification

## Purpose
Runs code tasks in `code` projects through the Codex app-server with Little Helper's sign-in or Codex's own login, inside a project-scoped sandbox, with approvals answered through the API.

## Requirements

### Requirement: Code tasks through the Codex app-server
`POST /v1/code/jobs {workspace, task, model?, read_only?}` SHALL start `codex app-server` in the project folder: `initialize` with client info, `initialized`, a `chatgptAuthTokens` login from Little Helper's sign-in with a private `CODEX_HOME`, `thread/start` and `turn/start` with the task. The job SHALL follow agent text, commands, file changes, the diff, token usage and errors until `turn/completed`.

#### Scenario: A code task runs in a code project with approvals
- **WHEN** a job asks to run a command and create a file, both are approved, and the job finishes
- **THEN** nothing is written before approval, the file exists afterwards, the job is completed with the final message, diff, tokens and model, its events show the command with its exit code, the file and the streamed text, and the app-server received client info, the login tokens, the sandbox and approval settings and the task

### Requirement: Following and stopping code jobs
Jobs SHALL be listed, shown with the events after a sequence number, limited to one running job per project, and stopped with `turn/interrupt`; token refresh requests SHALL be answered from the sign-in.

#### Scenario: Token refresh and stopping a task
- **WHEN** Codex asks to refresh the tokens during a long turn, a second job starts in the same project, and the first is stopped
- **THEN** the refresh is answered with the account id, the second job is refused with 409, and the first ends `interrupted` after `turn/interrupt`

### Requirement: Sandbox and approval mapping
Jobs SHALL use approval policy `on-request`; sandbox `workspace-write` with the project as the only writable root, or `read-only` for read-only jobs; network only when `codex.yaml` enables it and the project allows shell network; never `danger-full-access`. Approval requests SHALL wait for `accept`, `accept_for_session`, `decline` or `cancel` from the API; unknown decisions SHALL be refused.

#### Scenario: Declined commands and read-only jobs
- **WHEN** a read-only job asks for a command, an unknown decision is sent, then `decline`
- **THEN** the unknown decision answers 400, Codex receives `decline` and continues, and the thread and turn used the read-only sandbox

### Requirement: Which code tasks may run
Jobs SHALL run only in projects of the `code` template, never in `local-only` projects, only when the ChatGPT plan's use terms allow agent work, and only with a sign-in (or `auth: codex`). A failing turn or a missing program SHALL end the job `failed` with the error.

#### Scenario: Code tasks are refused outside code projects and without a sign-in
- **WHEN** jobs are started in a general project, an unknown project, with an empty task, with `keys.chatgpt: interactive`, in a local-only project, for a failing turn, with a missing program and without a sign-in
- **THEN** they answer 400, 404, 400, 400 naming agent work, 400 naming local-only, a `failed` job with Codex's error, a `failed` job naming the program, and 503 naming `lh login chatgpt`

### Requirement: ChatGPT tokens for Codex
The daemon SHALL give Codex a fresh access token with the ChatGPT account id and plan read from the `https://api.openai.com/auth` claims of the stored ID token (else of the access token), and never log them.

#### Scenario: The ChatGPT account id for Codex comes from the token claims
- **WHEN** the claims of a JWT with an account id, a non-JWT and a broken payload are read
- **THEN** the account id is returned for the first and nothing for the others
