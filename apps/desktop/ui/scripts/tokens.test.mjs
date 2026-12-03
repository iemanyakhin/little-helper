// @vitest-environment node
// Spec: design-system — Tokens as the source of truth; Contrast and accessibility baseline.
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { OUTPUT, contrast, generate, isStale, loadTokens, variables } from './tokens.mjs'

const script = fileURLToPath(new URL('./tokens.mjs', import.meta.url))

describe('tokens', () => {
  it('stale tokens detected', () => {
    const tokens = loadTokens()
    const committed = readFileSync(OUTPUT, 'utf8')
    expect(isStale(tokens, committed)).toBe(false)
    const changed = structuredClone(tokens)
    changed.theme.light.text.primary.$value = '{primitive.light.azure.11}'
    expect(isStale(changed, committed)).toBe(true)
    // the CLI check used by `npm run build` passes on the committed file
    expect(spawnSync(process.execPath, [script, '--check']).status).toBe(0)
  })

  it('every role in both themes', () => {
    const tokens = loadTokens()
    const v = variables(tokens)
    const light = v.light.map(([k]) => k)
    const dark = v.dark.map(([k]) => k)
    expect(light.length).toBeGreaterThan(40)
    expect(dark).toEqual(light)
    const css = generate(tokens)
    for (const name of ['--lh-bg-app', '--lh-text-primary', '--lh-accent-solid', '--lh-focus-ring', '--lh-shadow-1'])
      expect(light).toContain(name)
    expect(css).toContain(":root[data-theme='dark']")
    expect(css).toContain('prefers-color-scheme: dark')
    // primitives stay internal
    expect(css).not.toContain('--lh-primitive')
  })

  it('contrast pairs pass', () => {
    const rows = contrast(loadTokens())
    expect(rows.length).toBeGreaterThanOrEqual(80)
    expect(new Set(rows.map((r) => r.theme))).toEqual(new Set(['light', 'dark']))
    const failed = rows.filter((r) => !r.ok).map((r) => `${r.theme} ${r.fg} on ${r.bg}: ${r.value.toFixed(2)}`)
    expect(failed).toEqual([])
  })
})
