// Spec: design-system — Component set.
import { screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { renderWith } from '@/test-utils'
import { ComponentsPage, GALLERY_SECTIONS } from './components-page'

const SPEC_LIST = [
  'Button', 'Input', 'Textarea', 'Select', 'Switch', 'Dialog', 'Popover', 'Tooltip', 'Command palette', 'Tabs',
  'Badge', 'Card', 'Toast', 'Skeleton', 'ScrollArea', 'Sidebar layout', 'Approval card', 'Tool-call line',
  'Message bubble',
]

describe('gallery', () => {
  it('gallery lists every component', () => {
    expect([...GALLERY_SECTIONS]).toEqual(SPEC_LIST)
    renderWith(<ComponentsPage />)
    const headings = screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)
    expect(headings).toEqual(SPEC_LIST)
    expect(screen.getAllByTestId('gallery-section')).toHaveLength(SPEC_LIST.length)
  })

  it('extended mode adds details without removing sections', () => {
    renderWith(<ComponentsPage />, { mode: 'extended' })
    expect(screen.getByTestId('extended-note')).toBeInTheDocument()
    expect(screen.getAllByTestId('gallery-section')).toHaveLength(SPEC_LIST.length)
    expect(screen.getByText('gpt-6-luna', { selector: 'span.font-mono' })).toBeInTheDocument()
  })
})
