## MODIFIED Requirements

### Requirement: Capture from Telegram
A text message (or a caption) from the owner SHALL be stored in the Inbox without a model call, with source channel `telegram` and reference = the message id, and SHALL be answered within 2 seconds with «Во «Входящих»: <text>» followed by « (срок: <date>)» when the rules found a date. With the productivity module off the item SHALL still be stored and the reply SHALL say it was kept as a note and how to turn the module on. Voice notes SHALL be handled as in `telegram-voice`. Messages without text or voice SHALL get a reply that text and voice messages are accepted.

#### Scenario: Capture reply in time
- **GIVEN** chat 1001 is the owner and the productivity module is on
- **WHEN** it sends «купить подарок маме до пятницы» as message 55
- **THEN** the Inbox has that text with source `telegram`/`55`, and within 2 seconds of the update the chat gets a reply starting «Во «Входящих»: купить подарок маме до пятницы (срок:»

#### Scenario: Module off keeps a note
- **WHEN** the module is off and the owner sends «позвонить Олегу»
- **THEN** the item is stored and the reply has «заметка» and `lh module enable productivity`
