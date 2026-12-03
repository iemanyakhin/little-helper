## ADDED Requirements

### Requirement: Command menu and greeting
When polling starts the bot SHALL set its command menu with `setMyCommands` (`chat`, `capture`, `inbox`, `brief`, `stop`, `help`, described in the interface language); a failure SHALL only be logged. The confirmation after pairing SHALL say that messages go to the Inbox and give the example «? что у меня завтра» for asking the assistant.

#### Scenario: Command menu and greeting
- **WHEN** the bot starts polling and the owner pairs
- **THEN** `setMyCommands` was called with the six commands and the confirmation contains «? что у меня завтра»

### Requirement: Question captured by mistake
When a captured text looks like a question (it ends with «?» or its first word is a question word such as «что», «как», «когда», «сколько», «где», «почему»), the capture reply SHALL carry the button «Это вопрос — ответить». A press by the owner SHALL remove the item from the Inbox if it is still unprocessed and send its text to the assistant as a chat message.

#### Scenario: A question captured by mistake
- **WHEN** the owner sends «купить хлеб», then «что у меня завтра», and presses «Это вопрос — ответить»
- **THEN** only the second reply has the button, the assistant gets «что у меня завтра», the answer is sent, and the Inbox keeps only «купить хлеб»
