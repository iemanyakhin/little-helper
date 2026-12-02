# OKR (Objectives and Key Results)

For work or project goals with measurable results; fits teams. Usually a quarter.

## Structure
- **Objective:** qualitative, inspiring, one sentence. "Make onboarding painless for new users."
- **Key results (2–5):** measurable outcomes, not tasks. Each has metric, unit, baseline,
  target, data source. "Activation within 7 days: 32% → 50% (product analytics)."
- **Initiatives:** projects and next actions expected to move the KRs. They live in the
  task system, not in the OKR.

## Intake questions
1. What do you want to achieve this quarter, in one sentence?
2. How will we measure it? What is the number today?
3. Where does each number come from (sheet, query, git, calendar, manual)?
4. Which projects will move the numbers?

## Checks
- 2–5 KRs (`kr_count_2_to_5`), each with baseline and target (`kr_has_baseline_target`).
- KRs are outcomes, not activities ("publish 4 posts" is an initiative; "newsletter
  sign-ups 200 → 400" is a KR).
- Data source for every KR (`kr_has_source`).

## Scoring
Score each KR 0.0–1.0 as (current − baseline) / (target − baseline), capped at 1.0.
Compute with a tool. For stretch OKRs, ~0.7 is commonly treated as a good result; say which
convention the user follows.

## Review
- Weekly: KR values updated (automatically where possible), confidence 1–10, blockers.
- End of quarter: score, what moved the numbers, what to keep, what to drop.
