# cli-routing Specification

## Purpose
`lh route` commands: show the routing policy and budget state and explain which model a request would use and why.

## Requirements

### Requirement: Routing from the command line
`lh route explain <task> [--origin] [--project] [--model] [--json]` SHALL print the chosen model and class, the task and origin, every rule step and the notice, exiting 1 when no model may be used; `lh route status [--json]` SHALL print the policy file, class chains, spend against limits, key terms and the last decision.

#### Scenario: Explain a routing decision
- **WHEN** a code task, a background brief with a subscription model, a private class without a local model and the status are asked
- **THEN** the code task names the deep model and the `task` step, the brief names the local model with «условия ключа» and the downgrade notice, the private class exits 1 with «Модель: нет», status prints the spend with the limit and the key terms, and an invalid origin fails
