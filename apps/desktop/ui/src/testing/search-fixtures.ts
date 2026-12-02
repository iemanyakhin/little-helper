// Indexed documents of the Search screen tests (Vitest and Playwright): scenario 8's project.
import type { FakeOptions } from './fake-tauri.ts'

export const PROJECT_DIR = '/Users/me/Projects/Аналитика продаж Q4'

export const FILES: NonNullable<FakeOptions['files']> = [
  {
    path: `${PROJECT_DIR}/Бюджет.xlsx`,
    kind: 'spreadsheet',
    projects: ['ws-q4'],
    hits: [
      { locator: 'Лист1!A4', label: 'Лист1!A4', text: 'A4: Итоговый бюджет | B4: 1200000 (=SUM(B2:B3)) | C4: 1234500 (=SUM(C2:C3))' },
      { locator: 'Лист1', label: 'лист «Лист1»', text: 'Sheet «Лист1»: A1:C4, 4 rows × 3 columns; header: Статья | План | Факт' },
    ],
  },
  {
    path: `${PROJECT_DIR}/Заметки.md`,
    kind: 'text',
    projects: ['ws-q4'],
    hits: [{ locator: 'lines 3-3', label: 'строка 3', text: 'Обсудили итоговый бюджет на Q4 и сроки.' }],
  },
  {
    path: `${PROJECT_DIR}/Встреча.pptx`,
    kind: 'presentation',
    projects: ['ws-q4'],
    hits: [{ locator: 'slide 2', label: 'слайд 2 › «Содержимое»', text: 'Тариф для Альфы: 1 500 в месяц' }],
  },
  {
    path: '/Users/me/Documents/Contract.pdf',
    kind: 'pdf',
    hits: [{ locator: 'page 2', label: 'стр. 2', text: 'The total budget is 1234500 RUB per quarter' }],
  },
]

export const Q4_WORKSPACE = {
  workspace: { id: 'ws-q4', name: 'Аналитика продаж Q4', path: PROJECT_DIR, template: 'documents' },
}
