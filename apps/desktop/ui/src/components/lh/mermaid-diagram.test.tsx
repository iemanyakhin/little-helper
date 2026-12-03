// chat-diagrams scenarios in the chat answer (Mermaid itself is faked: jsdom has no SVG
// layout; the real library is exercised by e2e/diagrams.spec.ts).
import { act, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { MessageBubble } from '@/components/lh/message-bubble'
import { Toaster } from '@/components/ui/toast'
import { pngDataUrl, saveFile, sizedSvg, svgFile, svgSize } from '@/lib/diagram/export'
import { diagramTitle } from '@/lib/diagram/mermaid'
import { mermaidConfig, oklchToHex, readPalette } from '@/lib/diagram/theme'

const fake = vi.hoisted(() => ({
  imports: 0,
  configs: [] as Record<string, unknown>[],
  render: async (_id: string, text: string) => {
    if (text.includes('INVALID')) throw new Error('Parse error on line 2')
    return { svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100" width="100%" style="max-width: 200px"><text>${text.split('\n')[0]}</text></svg>` }
  },
}))

vi.mock('mermaid', () => {
  fake.imports++
  return {
    default: {
      initialize: (c: Record<string, unknown>) => fake.configs.push(c),
      render: (id: string, text: string) => fake.render(id, text),
    },
  }
})

const FLOW = 'flowchart LR\n  title План\n  A --> B'
const answer = (src: string, closed = true) => `Вот схема:\n\n\`\`\`mermaid\n${src}\n${closed ? '```\n\nГотово.' : ''}`

/** Light and dark token values as tokens.css defines them (jsdom does not load the CSS). */
const LIGHT = { '--lh-bg-surface': 'oklch(100% 0 0)', '--lh-text-primary': 'oklch(22% 0.01 265)' }
const DARK = { '--lh-bg-surface': 'oklch(22.5% 0.006 265)', '--lh-text-primary': 'oklch(94.5% 0.004 265)' }
const REST = [
  '--lh-bg-inset', '--lh-bg-raised', '--lh-border-subtle', '--lh-border-strong', '--lh-text-secondary', '--lh-accent-solid', '--lh-accent-text', '--lh-accent-subtle',
  '--lh-accent-subtle-border', '--lh-text-on-accent', '--lh-status-success-solid', '--lh-status-success-bg', '--lh-status-danger-solid', '--lh-status-danger-bg', '--lh-status-warning-bg',
]
function setTokens(t: Record<string, string>) {
  const s = document.documentElement.style
  for (const v of REST) s.setProperty(v, 'oklch(56% 0.135 244)')
  s.setProperty('--lh-font-sans', 'system-ui')
  for (const [k, v] of Object.entries(t)) s.setProperty(k, v)
}

beforeEach(() => {
  fake.configs.length = 0
  document.documentElement.removeAttribute('style')
})
afterEach(() => vi.restoreAllMocks())

describe('chat-diagrams', () => {
  it('Diagram rendered in an answer', async () => {
    render(<MessageBubble role="assistant">{answer(FLOW)}</MessageBubble>)
    expect(screen.getByText('Вот схема:')).toBeInTheDocument()
    expect(screen.getByText('Готово.')).toBeInTheDocument()
    const img = await screen.findByRole('img', { name: 'Диаграмма: План' })
    expect(img.querySelector('svg')).not.toBeNull()
    // strict, SVG text labels
    const c = fake.configs.at(-1)!
    expect(c.securityLevel).toBe('strict')
    expect(c.htmlLabels).toBe(false)
    // a second diagram does not import the library again
    render(<MessageBubble role="assistant">{answer('gantt\n  title Ремонт')}</MessageBubble>)
    await screen.findByRole('img', { name: 'Диаграмма: Ремонт' })
    expect(fake.imports).toBe(1)
  })

  it('Invalid diagram falls back to code', async () => {
    render(<MessageBubble role="assistant">{answer('flowchart LR\n  INVALID ->')}</MessageBubble>)
    const failed = await screen.findByTestId('diagram-failed')
    expect(failed.querySelector('pre')).toHaveTextContent('INVALID ->')
    expect(failed).toHaveTextContent('Не удалось нарисовать диаграмму')
    expect(screen.queryByRole('img')).toBeNull()
  })

  it('Unfinished block while streaming', async () => {
    const { rerender, container } = render(
      <MessageBubble role="assistant" streaming>
        {answer(FLOW, false)}
      </MessageBubble>,
    )
    expect(container.querySelector('pre.code')).toHaveTextContent('A --> B')
    // closed but the answer still streams: still code
    rerender(
      <MessageBubble role="assistant" streaming>
        {answer(FLOW)}
      </MessageBubble>,
    )
    expect(screen.queryByTestId('diagram')).toBeNull()
    rerender(<MessageBubble role="assistant">{answer(FLOW)}</MessageBubble>)
    expect(await screen.findByRole('img', { name: 'Диаграмма: План' })).toBeInTheDocument()
  })

  it('Diagram follows the theme', async () => {
    setTokens(LIGHT)
    document.documentElement.dataset.theme = 'light'
    render(<MessageBubble role="assistant">{answer(FLOW)}</MessageBubble>)
    await screen.findByRole('img')
    const light = fake.configs.at(-1)!.themeVariables as Record<string, unknown>
    expect(light.background).toBe('#ffffff')
    expect(light.darkMode).toBe(false)
    setTokens(DARK)
    await act(async () => {
      document.documentElement.dataset.theme = 'dark'
    })
    await waitFor(() => expect(screen.getByTestId('diagram')).toHaveAttribute('data-scheme', 'dark'))
    await waitFor(() => expect((fake.configs.at(-1)!.themeVariables as Record<string, unknown>).darkMode).toBe(true))
    const dark = fake.configs.at(-1)!.themeVariables as Record<string, string>
    expect(dark.background).toBe(oklchToHex(DARK['--lh-bg-surface']))
    expect(parseInt(dark.background.slice(1, 3), 16)).toBeLessThan(64)
    expect(parseInt(dark.textColor.slice(1, 3), 16)).toBeGreaterThan(200)
  })

  it('Code toggle and copy', async () => {
    const writeText = vi.fn(async () => {})
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
    render(
      <>
        <MessageBubble role="assistant">{answer(FLOW)}</MessageBubble>
        <Toaster />
      </>,
    )
    await screen.findByRole('img')
    const code = screen.getByRole('button', { name: 'Код' })
    expect(code).toHaveAttribute('aria-pressed', 'false')
    await userEvent.click(code)
    expect(code).toHaveAttribute('aria-pressed', 'true')
    expect(screen.getByTestId('diagram-code')).toHaveTextContent('A --> B')
    expect(screen.queryByRole('img')).toBeNull()
    await userEvent.click(screen.getByRole('button', { name: 'Копировать' }))
    expect(writeText).toHaveBeenCalledWith(FLOW)
    await userEvent.click(code)
    expect(await screen.findByRole('img', { name: 'Диаграмма: План' })).toBeInTheDocument()
  })

  it('Export SVG and PNG', async () => {
    const svg = (await fake.render('x', 'flowchart')).svg
    expect(svgFile(svg).startsWith('<?xml')).toBe(true)
    expect(svgSize(svg)).toEqual({ width: 200, height: 100 })
    const sized = sizedSvg(svg, 200, 100)
    expect(sized).toContain('width="200"')
    expect(sized).not.toContain('max-width')
    // PNG: the SVG drawn on a 2× canvas (jsdom has neither image decoding nor canvas)
    const drawn: number[][] = []
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
      fillRect: () => {},
      drawImage: (_i: unknown, x: number, y: number, w: number, h: number) => drawn.push([x, y, w, h]),
      set fillStyle(_v: string) {},
    } as unknown as CanvasRenderingContext2D)
    vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockReturnValue('data:image/png;base64,iVBORw0KGgo=')
    const src = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'src')!
    vi.spyOn(HTMLImageElement.prototype, 'src', 'set').mockImplementation(function (this: HTMLImageElement, v: string) {
      src.set!.call(this, v)
      setTimeout(() => this.onload?.(new Event('load')))
    })
    expect(await pngDataUrl(svg, '#ffffff')).toBe('data:image/png;base64,iVBORw0KGgo=')
    expect(drawn).toEqual([[0, 0, 400, 200]])
    // in the app: the save_export command with the title as the name
    const calls: [string, Record<string, unknown>][] = []
    ;(window as { __TAURI__?: unknown }).__TAURI__ = {
      core: { invoke: async (cmd: string, a: Record<string, unknown>) => (calls.push([cmd, a]), `/Users/me/Downloads/${String(a.name)}`) },
    }
    render(
      <>
        <MessageBubble role="assistant">{answer(FLOW)}</MessageBubble>
        <Toaster />
      </>,
    )
    await screen.findByRole('img')
    await userEvent.click(screen.getByRole('button', { name: 'Скачать SVG' }))
    await userEvent.click(screen.getByRole('button', { name: 'Скачать PNG' }))
    await waitFor(() => expect(calls).toHaveLength(2))
    expect(calls[0][0]).toBe('save_export')
    expect(calls[0][1]).toMatchObject({ name: 'План.svg', base64: false })
    expect(String(calls[0][1].contents)).toContain('<svg')
    expect(calls[1][1]).toMatchObject({ name: 'План.png', base64: true, contents: 'data:image/png;base64,iVBORw0KGgo=' })
    expect(await screen.findByText('Сохранено: /Users/me/Downloads/План.png')).toBeInTheDocument()
    // in a browser: a download link
    delete (window as { __TAURI__?: unknown }).__TAURI__
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})
    URL.createObjectURL ??= () => 'blob:x'
    URL.revokeObjectURL ??= () => {}
    expect(await saveFile('a.svg', '<svg/>', false)).toBeNull()
    expect(click).toHaveBeenCalled()
  })

  it('titles, token colors and config', () => {
    expect(diagramTitle('gantt\n    title Ремонт кухни\n    dateFormat YYYY-MM-DD')).toBe('Ремонт кухни')
    expect(diagramTitle('---\ntitle: Схема\n---\nflowchart LR')).toBe('Схема')
    expect(diagramTitle('mindmap\n  root((X))')).toBe('карта')
    expect(oklchToHex('oklch(100% 0 0)')).toBe('#ffffff')
    expect(oklchToHex('oklch(0% 0 0)')).toBe('#000000')
    // the azure accent
    expect(oklchToHex('oklch(56% 0.135 244)')).toMatch(/^#[0-4][0-9a-f][6-9a][0-9a-f][b-f][0-9a-f]$/)
    expect(readPalette()).toBeNull()
    expect(mermaidConfig('dark', null)).toMatchObject({ theme: 'dark', securityLevel: 'strict' })
  })
})
