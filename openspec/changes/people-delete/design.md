## Decisions

1. **Erase, not detach, facts.** A fact about the person is erased with its whole chain (history), even when it also names someone else: its text holds the deleted person's data, so detaching would keep it. Pending memory suggestions about the person are rejected (they are not restored).
2. **Interactions.** A meeting with only this person (or their merged entities) is removed. A meeting with other people too stays for them, without this person (its note stays: it is the other people's record too).
3. **Waiting items stay.** «Жду от Марины» is the user's own task; only its link to the person (`waiting_person_id`) is cleared, and restored on undo.
4. **Undo window: 7 days, local trash.** Shorter than threads (30 days) because a delete is usually about privacy. The trash lives in `lh.db`, outside the memory graph, its search index, model context, MCP and the git backup. `?now=true` (`lh people rm --now`) skips the trash. A restore puts back the same ids: entities, every fact version (`import_missing`), removed interactions, and the person into detached interactions that still exist.
5. **Not covered.** Older commits of the user's git memory backup keep what was backed up before (the same holds for erasing a fact); capture proposals waiting for review are left alone.
