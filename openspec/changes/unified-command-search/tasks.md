## 1. Matching and endpoint

- [x] 1.1 `lh_memory::people::text_match`; unit test `text_match_by_word_starts_only` («Word starts only»)
- [x] 1.2 `lh_proto::search`, feature `search_all`, `lhd::search_all`; lhd tests `first_name_finds_the_person_and_related_things` («First name finds the person»), `scattered_letters_find_nothing` («Scattered letters find nothing»)
- [x] 1.3 Tauri command `search_all` (+ capability); test in `apps/desktop/src-tauri/tests/search.rs`

## 2. Palette

- [x] 2.1 Own combobox/listbox palette with entity groups, word-start commands, layout retry, document search; vitest `src/app/palette.test.tsx` («⌘K «Иван»», «Keyboard opens a person», «Wrong layout», older service)
- [x] 2.2 axe: vitest `aria references exist and axe finds no violations`; e2e `e2e/a11y.spec.ts` every screen in both modes and the open palette («axe on the open palette and every screen»)
