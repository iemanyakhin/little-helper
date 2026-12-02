# Reflection on evidence, and lessons learned

## Principles
- **Evidence first.** Start from what the record shows: actions completed, KR values,
  logged hours, calendar, commits, notes. Quote the source ("12 of 15 planned sessions,
  from the habit log"). If data is missing, ask one question.
- **No moralising.** "Not yet" and "dropped on purpose" are neutral facts.
- **One decision per review:** continue / adjust / pause / drop / achieved.

## Weekly (2–5 minutes per goal)
1. What got done? (from the log)
2. Progress vs plan: metric now vs expected by now (compute it).
3. What got in the way?
4. One next step for next week.
Plus the framework's own questions from `assets/framework.yaml`.

## Monthly / quarterly
1. Trend of each metric (up / flat / down) with numbers.
2. Is the goal still relevant to the "why"?
3. Is capacity still realistic? (planned vs actual hours)
4. Decision and what changes in the plan.

## Retrospective (goal achieved, dropped or deadline passed)
1. What worked? What didn't? Why (the user's view first)?
2. Planned vs actual: deadline, total hours, number of milestones moved.
3. What would you do differently next time?
4. Record lessons (below) and ask whether to save them.

## Reflection file
`goals/<slug>/reflections/YYYY-MM-DD.md`:

```markdown
# Reflection 2026-12-04 (weekly)
Done: 3 runs (log), longest 4.2 km
Plan vs actual: expected 4.5 km by now → slightly behind
Blockers: two late meetings on run days
Decision: continue; move Tuesday run to morning
Next step: Tue 07:30 run 30 min @home
```

## Lessons learned
`goals/lessons.md`, one entry per lesson, so later analyses can reuse them:

```markdown
- date: 2026-12-04
  goal: write-thesis-chapter
  framework: project-planning
  area: learning
  lesson: Writing took ~1.5× the estimate; drafts went faster in the morning.
  evidence: 18 h planned vs 27 h logged (calendar, Nov 2026)
  apply: multiply writing estimates by 1.5; schedule writing before noon
```

When analysing a new goal, look up lessons with the same area or framework and mention
the relevant ones ("Last time, writing took 1.5× the estimate — plan for that?").
