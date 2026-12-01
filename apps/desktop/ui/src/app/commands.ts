// The ⌘K command registry. Screens that do not exist yet say they come later.

import type { Command } from '@/lib/types'

export const COMMANDS: Command[] = [
  { id: 'go.home', title: 'Главная', group: 'Перейти', keywords: ['home', 'начало'] },
  { id: 'go.today', title: 'Сегодня', group: 'Перейти', keywords: ['today', 'день'] },
  { id: 'go.inbox', title: 'Входящие', group: 'Перейти', keywords: ['inbox', 'разобрать'] },
  { id: 'go.actions', title: 'Следующие действия', group: 'Перейти', keywords: ['actions', 'задачи', 'дела'] },
  { id: 'go.goals', title: 'Цели', group: 'Перейти', keywords: ['goals'] },
  { id: 'go.chat', title: 'Чат', group: 'Перейти', keywords: ['chat', 'агент', 'спросить'] },
  { id: 'go.memory', title: 'Память', group: 'Перейти', keywords: ['memory', 'факты'] },
  { id: 'go.settings', title: 'Настройки', group: 'Перейти', keywords: ['settings', 'параметры'] },
  { id: 'go.legacy', title: 'Старый интерфейс', group: 'Перейти', keywords: ['legacy', 'old', 'прежний'] },
  { id: 'go.components', title: 'Компоненты', group: 'Перейти', keywords: ['components', 'дизайн', 'storybook'] },
  { id: 'new.chat', title: 'Новый чат', group: 'Создать', keywords: ['chat', 'разговор', 'ветка'] },
  { id: 'new.task', title: 'Новая задача', group: 'Создать', keywords: ['task', 'добавить', 'захват'] },
  { id: 'new.fact', title: 'Запомнить факт', group: 'Создать', keywords: ['remember', 'память'] },
  { id: 'view.mode', title: 'Расширенный режим', group: 'Вид', keywords: ['advanced', 'extended', 'pro', 'подробно', 'простой'] },
  { id: 'view.theme.system', title: 'Тема: как в системе', group: 'Вид', keywords: ['theme', 'system', 'auto'] },
  { id: 'view.theme.light', title: 'Тема: светлая', group: 'Вид', keywords: ['theme', 'light'] },
  { id: 'view.theme.dark', title: 'Тема: тёмная', group: 'Вид', keywords: ['theme', 'dark', 'ночь'] },
  { id: 'help.about', title: 'О программе', group: 'Справка', keywords: ['about', 'версия'] },
]

export const GROUPS: string[] = [...new Set(COMMANDS.map((c) => c.group))]
