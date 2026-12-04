## 1. Daemon

- [x] 1.1 `meeting_rules` table (migration 0019), `store/plan.rs`: rules, chat activity, check-ins of a period; `People::interaction_dates`
- [x] 1.2 `lhd::flows` (pure): periods, labels, rules, suggestions, sums in hours and counts, activity and goal views, observation facts and plain text; unit tests with fixed dates
- [x] 1.3 `Plans::flows|observe|add_rule|delete_rule`, routes `/v1/flows*`, feature `flows`
- [x] 1.4 Integration tests in `crates/lhd/tests/it/plan.rs` (week flows with remembered binding, comparison, observations)

## 2. Desktop

- [x] 2.1 Tauri commands `flows_get`, `flows_observe`, `flow_rules`, `flow_rule_add`, `flow_rule_delete`
- [x] 2.2 `src/components/lh/sankey.tsx` (`d3-sankey`, own SVG, table view, «Привязать», «Наблюдения»)
- [x] 2.3 «Куда ушло время» in «Итоги недели», «Куда шло время» in the goal reflection
- [x] 2.4 Fake bridge flows; Vitest `sankey.test.tsx`; Playwright in `e2e/plan.spec.ts`; showcase `review-flows`

## 3. Checks

- [x] 3.1 fmt, clippy, workspace tests, `openspec validate --all --strict`, UI checks
- [ ] 3.2 Live check by the user after `lh service update`: the week's flows on real data, bind a recurring meeting
