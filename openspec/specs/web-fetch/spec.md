# web-fetch Specification

## Purpose
Lets the agent read public web pages as untrusted data without becoming a path into the user's local network or the daemon itself.

## Requirements

### Requirement: Fetch a page
`web_fetch` (risk `read`, untrusted output) SHALL perform an HTTP(S) GET for a URL, follow at most 5 redirects, stop after 15 s or 5 MiB, convert HTML to readable text with links preserved, pass through plain text and JSON, and describe other content types (type and size) instead of returning bytes. The result SHALL start with the final URL and HTTP status.

#### Scenario: HTML page
- **WHEN** the model fetches an HTML page with a heading and a link
- **THEN** the result is text containing the heading and the link target, starting with the final URL and status 200

#### Scenario: Binary content
- **WHEN** the URL returns `application/pdf`
- **THEN** the result says the content type and size and does not include the bytes

### Requirement: Network boundaries
`web_fetch` SHALL refuse non-HTTP(S) schemes and any URL whose host resolves (including after redirects) to a loopback, private, link-local, unique-local or unspecified address.

#### Scenario: Daemon not reachable
- **WHEN** the model fetches `http://127.0.0.1:38470/v1/threads`
- **THEN** the tool refuses with "address not allowed" and sends no request

#### Scenario: Redirect to private network
- **WHEN** a public URL redirects to `http://192.168.1.1/`
- **THEN** the redirect is not followed and the tool returns an error
