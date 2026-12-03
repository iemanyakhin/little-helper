## ADDED Requirements

### Requirement: OCR for scans and pictures
Pictures (`png`, `jpg`, `jpeg`, `tif`, `tiff`, `heic`, `bmp`, `gif`, `webp`) SHALL be a format of kind `image`, read through text recognition; PDF pages without a text layer SHALL be recognized (at most 50 per read). Recognized blocks SHALL have the locator `OcrPage` (key `page N`, label «стр. N (OCR)») and the document SHALL warn that the text was recognized. The file index SHALL NOT index pictures.

#### Scenario: Scanned pages and images are read through OCR
- **WHEN** an OCR engine exists and a generated picture with «Invoice 4217 total» and a two-page PDF made of that picture are read
- **THEN** the picture's block is at «скан.png, стр. 1 (OCR)» with an OCR warning, and the PDF has the text on `OcrPage` 1 and 2 («стр. 2 (OCR)»)

### Requirement: OCR engines
The engine SHALL be Apple Vision through `osascript` on macOS, otherwise Tesseract (`pdftoppm` renders PDF pages); `LH_OCR=off` SHALL disable recognition and `LH_OCR=tesseract` SHALL skip Vision. Without an engine a picture SHALL fail with a message naming what to install and a scanned PDF SHALL get a warning.

#### Scenario: Engine choice
- **WHEN** the engine is chosen on macOS with osascript, with `LH_OCR=tesseract`, with `LH_OCR=off`, and on Linux with Tesseract without and with nothing
- **THEN** it is Apple Vision, Tesseract, none, Tesseract for images only, and none
