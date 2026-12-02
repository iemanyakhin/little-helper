## ADDED Requirements

### Requirement: Fallback without reasoning
A model fallback request for a time span (time tools and `lh eval temporal`) SHALL set reasoning `off`, for every provider, so thinking models answer directly.

#### Scenario: Fallback request disables reasoning
- **WHEN** the rules do not cover "через неделю после релиза" and the span is sent to the model
- **THEN** the model request sets reasoning `off`
