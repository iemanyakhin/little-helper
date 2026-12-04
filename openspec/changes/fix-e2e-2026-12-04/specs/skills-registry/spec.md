## ADDED Requirements

### Requirement: Links in import sources
The scan of a source SHALL list a folder reached more than once (through a link to a skill elsewhere in the source) once, by its path without links, so it is never reported as a duplicate of itself. In a git source, links to folders or a `SKILL.md` that lead outside the clone SHALL NOT be followed and SHALL be reported as skipped; local folders MAY link skills from anywhere.

#### Scenario: Links inside a source are followed once, links out are refused
- **WHEN** a git repository has `.agents/skills/coach` and `.agents/skills/review`, `.claude/skills/<name>` links to them, a `.claude/skills/secret` link to a skill outside the repository and a `leak/SKILL.md` link to a file outside it, and is imported; and a local folder with two links to the same skill is imported
- **THEN** `coach` and `review` are installed once each with path `.agents/skills/<name>`, `.claude/skills/secret` and `leak` are skipped as leading outside the source, `secret` is not installed, and the local folder installs its skill once with nothing skipped
