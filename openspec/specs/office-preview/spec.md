# office-preview Specification

## Purpose
Optional before/after page previews of Office edits rendered with LibreOffice when it is installed.

## Requirements

### Requirement: Before and after previews when LibreOffice is installed
When `soffice` is installed, `office_edit` SHALL add before/after previews of the edited page (the first change's slide, else page 1) to the approval details: LibreOffice headless to PDF with Little Helper's own profile (formulas recalculated on load), one conversion at a time, each in its own folder, killed after 60 s, failed without a PDF; `pdftoppm` to PNG, or the PDF without it. A failed preview SHALL NOT fail the edit; without `soffice` there SHALL be no preview.

#### Scenario: Preview renders before and after with own profile
- **WHEN** an edit of «budget.xlsx» is previewed with `soffice` and `pdftoppm` available
- **THEN** two PNG files are made in separate folders and the profile holds `OOXMLRecalcMode`, passed to LibreOffice as `-env:UserInstallation=file://…/lo-profile`

#### Scenario: Preview without PDF is an error
- **WHEN** LibreOffice exits without writing a PDF
- **THEN** the preview fails with «finished without a PDF»

#### Scenario: Preview times out
- **WHEN** a conversion runs longer than the timeout
- **THEN** it is killed and the preview fails with a timeout

#### Scenario: Preview without pdftoppm gives the PDF
- **WHEN** `pdftoppm` is not installed and slide 2 is previewed
- **THEN** the preview is the PDF, and the page for a change at «slide 3 › Title 1» is 3 (1 for a cell)
