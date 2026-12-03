## ADDED Requirements

### Requirement: Prepare for a meeting
`POST /v1/people/{ref}/prepare` SHALL answer the person's summary, the next calendar meeting with the person within 30 days, up to 10 current facts, the open waiting items and the last three interactions, all computed by code. The chat model SHALL only phrase `summary` and `topics` from the person card, under the privacy rule of model calls (private persons only to local models).

#### Scenario: Prepare for a meeting
- **WHEN** a non-private person with an upcoming meeting, a fact, an interaction and a waiting item is prepared, and then a private person with a cloud model
- **THEN** the model request contains the fact, the interaction, the waiting item and the meeting, and the answer lists them with the model's summary and topics

### Requirement: Meeting brief without a model
Without a model, for a private person with a cloud model, or when the model fails, the prepare answer SHALL keep the lists and carry a `note` instead of the model text.

#### Scenario: Private person with a cloud model
- **WHEN** a private person is prepared while the chat model is a cloud one
- **THEN** no model is called and the answer has the lists, no summary and a note
