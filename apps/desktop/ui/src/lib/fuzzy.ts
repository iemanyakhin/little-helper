// Fuzzy matching for ⌘K (from spikes/ui-react).
// Subsequence match with bonuses for word starts and runs; ё = е; a query typed
// in the wrong keyboard layout (ЙЦУКЕН <-> QWERTY, e.g. «ctujlyz» -> «сегодня»)
// also matches. Signature fits both cmdk's and bits-ui's `filter` prop.

const EN = "qwertyuiop[]asdfghjkl;'zxcvbnm,.`"
const RU = 'йцукенгшщзхъфывапролджэячсмитьбюё'
const EN_TO_RU = new Map([...EN].map((c, i) => [c, RU[i]]))
const RU_TO_EN = new Map([...RU].map((c, i) => [c, EN[i]]))

function norm(s: string): string {
  return s.toLowerCase().replaceAll('ё', 'е')
}

export function swapLayout(q: string): string {
  return [...q.toLowerCase()].map((c) => EN_TO_RU.get(c) ?? RU_TO_EN.get(c) ?? c).join('')
}

/** 0 = no match, else (0, 1]. */
export function scoreOne(text: string, query: string): number {
  const t = norm(text)
  const q = norm(query).replace(/\s+/g, '')
  if (!q) return 1
  if (t.startsWith(q)) return 1
  if (t.includes(q)) return 0.9
  let ti = 0
  let score = 0
  let run = 0
  for (const ch of q) {
    const found = t.indexOf(ch, ti)
    if (found < 0) return 0
    const wordStart = found === 0 || /[\s\-—«(]/.test(t[found - 1])
    run = found === ti ? run + 1 : 0
    score += 1 + (wordStart ? 2 : 0) + run
    ti = found + 1
  }
  return Math.min(0.85, score / (q.length * 4))
}

export function fuzzyScore(value: string, search: string, keywords: string[] = []): number {
  const candidates = [value, ...keywords]
  const queries = [search, swapLayout(search)]
  let best = 0
  for (const c of candidates) for (const q of queries) best = Math.max(best, scoreOne(c, q))
  return best
}

const words = (s: string) => norm(s).split(/[^\p{L}\p{N}]+/u).filter(Boolean)

/**
 * Word-start match for the unified ⌘K search (change unified-command-search): every query
 * word must be the start of some word of the text (two letters or more; one letter only as a
 * whole word). No subsequence matching: «Иван» never matches «Скрыть или показать боковую
 * панель». 1 when the text starts with the query, 0.8 otherwise, 0 for no match.
 */
export function wordStartScore(text: string, query: string): number {
  const qw = words(query)
  if (!qw.length) return 0
  const tw = words(text)
  for (const q of qw) {
    const hit = tw.some((w) => w === q || (q.length >= 2 && w.startsWith(q)))
    if (!hit) return 0
  }
  return tw.join(' ').startsWith(qw.join(' ')) ? 1 : 0.8
}

/** [`wordStartScore`] over a title and its keywords, also with the query in the other layout. */
export function commandScore(title: string, keywords: string[], query: string): number {
  let best = 0
  for (const q of [query, swapLayout(query)])
    for (const c of [title, ...keywords]) best = Math.max(best, c === title ? wordStartScore(c, q) : wordStartScore(c, q) * 0.9)
  return best
}

/** The query in the other keyboard layout when it has Latin letters only and looks mistyped. */
export function otherLayout(query: string): string | null {
  return /^[a-z\s[\];',.`]+$/i.test(query.trim()) ? swapLayout(query.trim()) : null
}
