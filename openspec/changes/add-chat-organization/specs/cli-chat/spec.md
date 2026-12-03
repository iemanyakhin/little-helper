## MODIFIED Requirements

### Requirement: Listing and showing threads
`lh threads` SHALL list threads (id, status, last update, a pin mark, a «[Telegram]» mark, title, project), pinned first; `--project <name|id|none>`, `--archived`, `--deleted` and `--search <words>` SHALL narrow it as the API filters do (a search hit prints its snippet on the next line), and `--json` SHALL print the threads as JSON. `lh thread show <id>` SHALL print the journal as a readable transcript (user and assistant messages, failures, stops).

#### Scenario: Transcript
- **WHEN** a thread has one exchange and the user runs `lh thread show <id>`
- **THEN** the output shows the user message and the assistant answer in order

## ADDED Requirements

### Requirement: Organizing threads
`lh thread rename <id> <title…>`, `move <id> <project|none>`, `pin`, `unpin`, `archive`, `unarchive`, `delete` and `restore` SHALL call the daemon and print one Russian line with the result; `delete` SHALL print until when and how the thread can be restored (`lh thread restore <id>`).

#### Scenario: Organizing threads
- **WHEN** the user renames a thread to «Кухня: смета», pins it, searches «ОЛЕГА», moves it to `none`, archives it, deletes it and restores it
- **THEN** the search lists it pinned with the matching message, the plain list stops showing it after archiving while `--archived` shows it, `delete` prints «Удалён. Вернуть до … lh thread restore <id>», `lh thread show` fails and `--deleted` lists it until `restore` prints «Восстановлен: «Кухня: смета»»
