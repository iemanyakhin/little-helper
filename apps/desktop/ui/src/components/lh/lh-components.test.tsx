// Spec: design-system — Component set (approval keys, tool-call line).
import { fireEvent, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import type { Approval, ToolCall } from '@/lib/types'
import { renderWith } from '@/test-utils'
import { ApprovalCard } from './approval-card'
import { MessageBubble } from './message-bubble'
import { ToolCallLine } from './tool-call-line'

const pending = (id: string): Approval => ({
  id,
  title: `Действие ${id}`,
  skill: 'Файлы',
  dest: 'на устройстве',
  reversible: true,
  status: 'pending',
})

describe('approval card', () => {
  it('approval from the keyboard', () => {
    const onDecide = vi.fn()
    renderWith(
      <>
        <ApprovalCard approval={pending('a1')} onDecide={onDecide} autoFocus />
        <ApprovalCard approval={pending('a2')} onDecide={onDecide} />
      </>,
    )
    const [first, second] = screen.getAllByTestId('approval')
    expect(first).toHaveFocus()
    fireEvent.keyDown(first, { key: 'Enter', metaKey: true })
    second.focus()
    fireEvent.keyDown(second, { key: 'Escape' })
    expect(onDecide.mock.calls).toEqual([
      ['a1', 'allow'],
      ['a2', 'deny'],
    ])
  })

  it('decided card has no buttons and ignores keys', () => {
    const onDecide = vi.fn()
    renderWith(<ApprovalCard approval={{ ...pending('a1'), status: 'allowed' }} onDecide={onDecide} />)
    expect(screen.queryByRole('button')).toBeNull()
    fireEvent.keyDown(screen.getByTestId('approval'), { key: 'Enter', metaKey: true })
    expect(onDecide).not.toHaveBeenCalled()
    expect(screen.getByText('✓ Разрешено')).toBeInTheDocument()
  })
})

describe('tool-call line', () => {
  const tool: ToolCall = {
    id: 't1',
    name: 'memory_search',
    label: 'Ищу в памяти',
    summary: '2 источника',
    detail: 'Нашёл 2 факта',
    args: '{"query":"план"}',
    status: 'done',
    ms: 142,
  }

  it('tool-call line expands', async () => {
    const user = userEvent.setup()
    renderWith(<ToolCallLine tool={tool} />)
    const line = screen.getByRole('button', { name: /Ищу в памяти/ })
    expect(line).toHaveAttribute('aria-expanded', 'false')
    expect(screen.queryByText('Нашёл 2 факта')).toBeNull()
    line.focus()
    await user.keyboard('{Enter}')
    expect(line).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getByText('Нашёл 2 факта')).toBeInTheDocument()
    // Simple mode: no raw arguments, no duration
    expect(screen.queryByText(/"query"/)).toBeNull()
    expect(screen.queryByText('142 мс')).toBeNull()
  })

  it('extended mode adds duration and arguments', async () => {
    const user = userEvent.setup()
    renderWith(<ToolCallLine tool={tool} />, { mode: 'extended' })
    expect(screen.getByText('142 мс')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: /Ищу в памяти/ }))
    expect(screen.getByText(/"query"/)).toBeInTheDocument()
  })
})

describe('message bubble', () => {
  it('labels the speaker for screen readers and marks streaming', () => {
    renderWith(
      <>
        <MessageBubble role="user">Привет</MessageBubble>
        <MessageBubble role="assistant" streaming meta={{ privacy: 'local', model: 'qwen3:8b' }}>
          Здравствуйте
        </MessageBubble>
      </>,
    )
    expect(screen.getByTestId('msg-user')).toHaveTextContent('Вы: Привет')
    const answer = screen.getByTestId('msg-assistant')
    expect(answer).toHaveAttribute('aria-busy', 'true')
    expect(answer).toHaveTextContent('на устройстве')
    // model is Extended-only
    expect(answer).not.toHaveTextContent('qwen3:8b')
  })
})
