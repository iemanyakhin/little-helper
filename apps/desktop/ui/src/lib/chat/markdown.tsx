import { Fragment, lazy, Suspense, type ReactNode } from 'react'

// The diagram component (and Mermaid behind it) loads only when an answer has a diagram.
const MermaidDiagram = lazy(() => import('@/components/lh/mermaid-diagram').then((m) => ({ default: m.MermaidDiagram })))

// A small Markdown subset for answers (prototype chat.html shows paragraphs, numbered lists
// and bold): paragraphs, `-`/`*` and `1.` lists, ``` code blocks, `#` headings as bold lines,
// **bold** and `code` inline. A closed ```mermaid block of a finished answer is drawn as a
// diagram (change add-chat-diagrams). It builds React elements (never HTML strings), so model text
// cannot inject markup.

/** Inline **bold** and `code`. */
export function inline(text: string): ReactNode[] {
  const out: ReactNode[] = []
  const re = /(\*\*[^*\n]+\*\*|`[^`\n]+`)/g
  let last = 0
  let k = 0
  for (const m of text.matchAll(re)) {
    if (m.index > last) out.push(text.slice(last, m.index))
    const tok = m[0]
    out.push(
      tok.startsWith('**') ? (
        <b key={k++}>{tok.slice(2, -2)}</b>
      ) : (
        <code key={k++} className="rounded-xs bg-inset px-1 font-mono text-[0.9em]">
          {tok.slice(1, -1)}
        </code>
      ),
    )
    last = m.index + tok.length
  }
  if (last < text.length) out.push(text.slice(last))
  return out
}

type Block =
  | { kind: 'p'; lines: string[] }
  | { kind: 'ol' | 'ul'; items: string[]; start: number }
  | { kind: 'code'; text: string; lang: string; closed: boolean }
  | { kind: 'h'; text: string }

export function blocks(src: string): Block[] {
  const out: Block[] = []
  const lines = src.replace(/\r\n/g, '\n').split('\n')
  let i = 0
  while (i < lines.length) {
    const line = lines[i]
    if (/^```/.test(line)) {
      const lang = line.slice(3).trim().split(/\s+/)[0]?.toLowerCase() ?? ''
      const body: string[] = []
      i++
      while (i < lines.length && !/^```/.test(lines[i])) body.push(lines[i++])
      const closed = i < lines.length
      i++
      out.push({ kind: 'code', text: body.join('\n'), lang, closed })
      continue
    }
    if (!line.trim()) {
      i++
      continue
    }
    const h = line.match(/^#{1,6}\s+(.*)$/)
    if (h) {
      out.push({ kind: 'h', text: h[1] })
      i++
      continue
    }
    const ol = line.match(/^\s*(\d+)[.)]\s+(.*)$/)
    const ul = line.match(/^\s*[-*•]\s+(.*)$/)
    if (ol || ul) {
      const kind = ol ? 'ol' : 'ul'
      const items: string[] = []
      const start = ol ? Number(ol[1]) : 1
      while (i < lines.length) {
        const m = kind === 'ol' ? lines[i].match(/^\s*\d+[.)]\s+(.*)$/) : lines[i].match(/^\s*[-*•]\s+(.*)$/)
        if (m) items.push(m[1])
        else if (lines[i].trim() && /^\s{2,}/.test(lines[i]) && items.length) items[items.length - 1] += ' ' + lines[i].trim()
        else break
        i++
      }
      out.push({ kind, items, start })
      continue
    }
    const para: string[] = []
    while (i < lines.length && lines[i].trim() && !/^```/.test(lines[i]) && !/^\s*(\d+[.)]|[-*•])\s+/.test(lines[i]) && !/^#{1,6}\s/.test(lines[i]))
      para.push(lines[i++])
    out.push({ kind: 'p', lines: para })
  }
  return out
}

export function Markdown({ text, tail, streaming }: { text: string; tail?: ReactNode; streaming?: boolean }) {
  const bs = blocks(text)
  if (!bs.length) return <p>{tail}</p>
  return (
    <>
      {bs.map((b, n) => {
        const end = n === bs.length - 1 ? tail : null
        switch (b.kind) {
          case 'code':
            if (b.lang === 'mermaid' && b.closed && !streaming && b.text.trim())
              return (
                <Fragment key={n}>
                  <Suspense fallback={<pre className="code mb-2">{b.text}</pre>}>
                    <MermaidDiagram source={b.text} />
                  </Suspense>
                  {end}
                </Fragment>
              )
            return (
              <pre key={n} className="code mb-2">
                {b.text}
                {end}
              </pre>
            )
          case 'h':
            return (
              <p key={n}>
                <b>{inline(b.text)}</b>
                {end}
              </p>
            )
          case 'ol':
          case 'ul': {
            const L = b.kind
            return (
              <L key={n} start={L === 'ol' && b.start !== 1 ? b.start : undefined}>
                {b.items.map((it, j) => (
                  <li key={j}>
                    {inline(it)}
                    {j === b.items.length - 1 && end}
                  </li>
                ))}
              </L>
            )
          }
          default:
            return (
              <p key={n}>
                {b.lines.map((l, j) => (
                  <Fragment key={j}>
                    {j > 0 && <br />}
                    {inline(l)}
                  </Fragment>
                ))}
                {end}
              </p>
            )
        }
      })}
    </>
  )
}
