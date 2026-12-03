// Human error texts (change humane-error-texts). Error codes from the daemon, the model
// client and the app map to what happened and what to do next; the texts come from the Rust
// catalog (`crates/lh-core/src/errors.rs`, generated into catalog.gen.json). The raw
// `[code] message` is shown only in Extended mode, under «Подробности для разработчика».

import { OUTDATED_CODE, isOutdated } from '@/lib/compat'
import catalog from '@/lib/catalog.gen.json'

interface Entry {
  title: string
  hint: string
}

const ERRORS = catalog.errors as Record<string, Entry>
const ALIASES = catalog.errorAliases as Record<string, string>

/** Codes whose message says which field or value is wrong: kept after the hint. */
const SPECIFIC = ['invalid_request', 'conflict', 'ambiguous']

export interface HumanError {
  /** Canonical code (aliases resolved; unknown codes become `internal`). */
  code: string
  title: string
  hint: string
  /** `title hint`, for places that show one line. */
  text: string
  /** `[code] message` as it came, for the details. */
  raw: string
}

/** The canonical code of `code`. */
export function canonicalCode(code: string): string {
  const c = code.trim()
  return ALIASES[c] ?? c
}

/** Texts of an error code (and its message for the details). */
export function humanError(code: string | null | undefined, message?: unknown): HumanError {
  const given = (code ?? '').trim()
  let c = canonicalCode(given || catalog.unknownError)
  if (!ERRORS[c]) c = catalog.unknownError
  const e = ERRORS[c]
  const msg = message === undefined || message === null ? '' : String(message)
  // validation errors: the daemon's message names the field or value, the generic hint does not
  const specific = SPECIFIC.includes(c) && msg.trim() ? ` (${msg.trim()})` : ''
  return {
    code: c,
    title: e.title,
    hint: e.hint + specific,
    text: `${e.title} ${e.hint}${specific}`,
    raw: given ? `[${given}] ${msg}`.trim() : msg,
  }
}

/** Texts of anything a command rejected with: `{code, message}`, an Error or a string. */
export function describeError(e: unknown): HumanError {
  if (isOutdated(e)) {
    const m = (e as { message?: unknown }).message
    return humanError(OUTDATED_CODE, m)
  }
  if (e && typeof e === 'object' && 'code' in e) {
    const c = e as { code: unknown; message?: unknown }
    return humanError(String(c.code), c.message)
  }
  const m = e instanceof Error ? e.message : String(e)
  return humanError(null, m)
}

/** Where the main action of an error leads (a hash route) and its label. */
const ACTIONS: Record<string, { label: string; hash: string }> = {
  no_model: { label: 'Открыть настройки', hash: '#/settings' },
  auth: { label: 'Открыть настройки', hash: '#/settings' },
  billing: { label: 'Выбрать модель', hash: '#/settings' },
  module_disabled: { label: 'Открыть настройки', hash: '#/settings' },
  permission_denied: { label: 'Открыть настройки', hash: '#/settings' },
  backup_failed: { label: 'Открыть настройки', hash: '#/settings' },
  no_target: { label: 'Открыть настройки', hash: '#/settings' },
  mcp_unavailable: { label: 'Открыть «Расширения»', hash: '#/extensions' },
}

export function errorAction(code: string): { label: string; hash: string } | null {
  return ACTIONS[canonicalCode(code)] ?? null
}
