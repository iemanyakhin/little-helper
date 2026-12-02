## ADDED Requirements

### Requirement: Extensions screen with skills
The desktop app SHALL have an Extended screen «Расширения» (`#/extensions`, also in ⌘K) whose «Навыки» section lists installed skills (name, description, scripts and origin badges), offers import from the available sources and from a typed folder or git URL, shows the import result, and removes a skill after confirmation. It SHALL pass axe checks in light and dark themes.

#### Scenario: Skills section
- **WHEN** the screen opens with two skills and the user imports from `claude` and removes one skill
- **THEN** both skills are listed with their badges, the imported skill appears with a toast, the removed one disappears, and axe finds no violations in either theme
