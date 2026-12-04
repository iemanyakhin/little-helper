## ADDED Requirements

### Requirement: Delete a person with undo
The person page «…» menu SHALL have «Удалить». It SHALL ask first, saying that facts are erased, meetings with only the person removed, shared ones kept, waiting items kept and that the person can be returned within 7 days. After the delete the app SHALL open the people list with a toast «Удалён: <имя>» and «Отменить», which restores the person and opens their page.

#### Scenario: Delete a person with undo
- **WHEN** «Удалить» is chosen, cancelled, chosen again and confirmed, and «Отменить» is pressed in the toast
- **THEN** nothing is deleted on cancel; the confirmed delete opens the list without the person; «Отменить» restores them and opens their page
