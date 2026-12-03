## ADDED Requirements

### Requirement: Mermaid diagrams in answers
The desktop chat SHALL draw a fenced code block with the language `mermaid` in an assistant answer as a diagram once its closing fence has arrived and the answer is no longer streaming; until then it SHALL be a code block. The `mermaid` library SHALL load only with the first diagram, with `securityLevel` `strict` and HTML labels off. The other blocks of the answer SHALL render as before.

#### Scenario: Diagram rendered in an answer
- **WHEN** an answer contains text and a closed ```mermaid block with a flowchart titled «План»
- **THEN** the text is shown, the block is replaced by an SVG diagram named «Диаграмма: План», and the library was loaded once


#### Scenario: Unfinished block while streaming
- **WHEN** an answer is streaming and its ```mermaid block has no closing fence yet
- **THEN** the source is shown as a code block and nothing is drawn until the answer has finished

### Requirement: Diagram fallback and accessible name
A block that Mermaid cannot parse or draw SHALL stay a code block with the note «Не удалось нарисовать диаграмму». A drawn diagram SHALL have the role `img` and the accessible name «Диаграмма: <title>» (the `title` line of the source, else the diagram type).

#### Scenario: Invalid diagram falls back to code
- **WHEN** a ```mermaid block cannot be parsed
- **THEN** its source is shown as a code block with the note «Не удалось нарисовать диаграмму»

### Requirement: Diagram theme
Diagrams SHALL use the design tokens of the current theme (surface, text, border and the azure accent) and SHALL be redrawn when the theme changes between light and dark.

#### Scenario: Diagram follows the theme
- **WHEN** a diagram is shown in the light theme and the theme is switched to dark
- **THEN** it is drawn again with the dark token colors (dark background color, light text color)

#### Scenario: Gantt and mind map in both themes
- **WHEN** a chat answer has a gantt chart and a mind map, viewed in the light and the dark theme
- **THEN** both diagrams are drawn and the page has no accessibility violations

### Requirement: Diagram toolbar and export
Each diagram SHALL have a toolbar with «Код» (toggles the source as a code block, pressed state announced), «Копировать» (copies the source) and export to SVG and PNG. In the app the export SHALL be saved by the app command `save_export` into the Downloads folder under a free name (`<name> (2).<ext>` when taken), only for the extensions `svg` and `png`, and shown in the file manager; the app SHALL tell where the file was saved. Outside the app the export SHALL be offered as a browser download.

#### Scenario: Code toggle and copy
- **WHEN** the user presses «Код» and then «Копировать» on a diagram
- **THEN** the source is shown as code with «Код» pressed, and the clipboard holds the source

#### Scenario: Export SVG and PNG
- **WHEN** the user exports a diagram as SVG and as PNG
- **THEN** the SVG file holds the drawn `<svg>` markup and the PNG file is a PNG image, both named after the diagram title

#### Scenario: Export saved to Downloads
- **WHEN** `save_export` is called twice with `plan.svg` and once with `x.exe`
- **THEN** `plan.svg` and `plan (2).svg` are written to the Downloads folder and `x.exe` is refused

### Requirement: Diagram data tool
The daemon SHALL offer the tool `diagram_data` (risk `read`, module `productivity`) with `kind` (`gantt` or `mindmap`) and one of `project` (id or outcome; default the thread's project) or `goal` (id or title). It SHALL return JSON computed by code with a ready Mermaid source: Gantt bars and milestones (goal targets, key results), or a mind map tree. An unknown subject SHALL be an error result.

#### Scenario: Gantt data for a goal
- **WHEN** the model calls `diagram_data {kind: gantt, goal}` for a goal from 2026-12-01 to 2027-05-01 with a linked project and two key results, one done
- **THEN** the goal span is a bar from 2026-12-01 to 2027-05-01, the project's tasks form a section, the done key result is a done milestone on its completion date and the open one a milestone on 2027-05-01

#### Scenario: Mind map of a goal
- **WHEN** the model calls `diagram_data {kind: mindmap, goal}`
- **THEN** the tree's root is the goal title with branches for key results (with percent) and for each linked project with its open tasks, and the Mermaid source starts with `mindmap`

#### Scenario: Unknown diagram subject
- **WHEN** the model calls `diagram_data` with a project that does not exist, or with both `project` and `goal`
- **THEN** it receives an error result

### Requirement: Gantt date rules
Done tasks SHALL end on their completion date, open tasks with a past due date SHALL sit on that date as `overdue`, tasks with a due date SHALL end on it and start at `defer_until` or at the later of today and the due date minus the estimate (8 hours a day), tasks without a due date SHALL last their estimate (at least a day) from `defer_until` or today. Someday, reference and trashed items SHALL be left out. Mermaid end dates SHALL be exclusive (inclusive end plus one day).

#### Scenario: Gantt data for a project
- **GIVEN** today is 2026-12-01 and a project with a done task, an overdue task, a task due 2026-12-10 with a 16-hour estimate, a task without a due date and a someday task, and a goal with target 2027-05-01 linked to it
- **WHEN** the model calls `diagram_data {kind: gantt, project}`
- **THEN** the bars are the done task ending on its completion date, the overdue task on its due date, the 16-hour task from 2026-12-09 to 2026-12-10, the undated task on 2026-12-01, the someday task is absent, the goal target is a milestone on 2027-05-01, and the Mermaid source starts with `gantt` and uses exclusive end dates

### Requirement: Diagram guidance for the model
The system prompt SHALL tell the model that the chat draws fenced ```mermaid blocks (gantt, mindmap, flowchart, timeline), to answer with one when a picture helps (a plan over time, a decomposition, a process), to take dates and numbers only from tools (`diagram_data` for projects and goals) and never invent them, and to keep labels short plain text.

#### Scenario: Diagram guidance in the system prompt
- **WHEN** a model call is made
- **THEN** its system prompt mentions ```mermaid, `diagram_data` and that dates come from tools

### Requirement: Diagrams in Telegram
When an answer sent to Telegram contains a complete ```mermaid block, the block SHALL stay a code block and the line «📊 Диаграмма — в приложении» (English: «📊 Diagram — open the app») SHALL follow it.

#### Scenario: Diagram in a Telegram answer
- **WHEN** a Telegram chat answer contains text and a ```mermaid gantt block
- **THEN** the sent message holds the source as a code block followed by «📊 Диаграмма — в приложении»
