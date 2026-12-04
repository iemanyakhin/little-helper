## ADDED Requirements

### Requirement: Continue or start over
The «Обзор» screen SHALL ask, for an open review prepared on an earlier day, whether to continue it («Продолжить», keeps it and hides the question) or start over («Начать заново», `review_start` with `fresh`), naming the day it was started.

#### Scenario: Review from an earlier day asks to continue or start over
- **WHEN** the screen opens with a review prepared on 2 December and the user picks «Продолжить», and in another run «Начать заново»
- **THEN** the question names «2 декабря»; «Продолжить» hides it without a `review_start`; «Начать заново» sends `review_start {fresh: true}` and shows the new review
