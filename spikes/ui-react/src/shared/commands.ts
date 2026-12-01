// Shared (identical in both spikes): command registry for ⌘K.

import type { Command } from './types'

export const COMMANDS: Command[] = [
  { id: 'go.today', title: 'Сегодня', group: 'Перейти', keywords: ['today', 'день', 'главная'], shortcut: '⌘1' },
  { id: 'go.inbox', title: 'Входящие', group: 'Перейти', keywords: ['inbox', 'разобрать'], shortcut: '⌘2' },
  { id: 'go.actions', title: 'Следующие действия', group: 'Перейти', keywords: ['actions', 'задачи', 'дела'], shortcut: '⌘3' },
  { id: 'go.goals', title: 'Цели', group: 'Перейти', keywords: ['goals'], shortcut: '⌘4' },
  { id: 'go.chat', title: 'Чат', group: 'Перейти', keywords: ['chat', 'агент', 'спросить'], shortcut: '⌘5' },
  { id: 'go.memory', title: 'Память', group: 'Перейти', keywords: ['memory', 'факты'], shortcut: '⌘6' },
  { id: 'go.settings', title: 'Настройки', group: 'Перейти', keywords: ['settings', 'параметры'], shortcut: '⌘,' },
  { id: 'new.task', title: 'Новая задача', group: 'Создать', keywords: ['task', 'добавить', 'захват'], shortcut: '⌘N' },
  { id: 'new.chat', title: 'Новый чат', group: 'Создать', keywords: ['chat', 'очистить', 'ветка'], shortcut: '⇧⌘N' },
  { id: 'new.goal', title: 'Новая цель', group: 'Создать', keywords: ['goal'] },
  { id: 'new.fact', title: 'Запомнить факт', group: 'Создать', keywords: ['remember', 'память'] },
  { id: 'chat.stop', title: 'Остановить ответ', group: 'Чат', keywords: ['stop', 'стоп', 'прервать'], shortcut: 'Esc' },
  { id: 'chat.retry', title: 'Повторить ответ', group: 'Чат', keywords: ['retry', 'ещё раз'] },
  { id: 'chat.copy', title: 'Копировать последний ответ', group: 'Чат', keywords: ['copy', 'скопировать'] },
  { id: 'chat.seed', title: 'Загрузить 1000 сообщений (тест)', group: 'Чат', keywords: ['seed', 'bench', 'тест'] },
  { id: 'view.sidebar', title: 'Показать или скрыть боковую панель', group: 'Вид', keywords: ['sidebar'], shortcut: '⌘\\' },
  { id: 'view.advanced', title: 'Расширенный режим', group: 'Вид', keywords: ['advanced', 'подробно'] },
  { id: 'view.compact', title: 'Компактная плотность', group: 'Вид', keywords: ['compact', 'density'] },
  { id: 'memory.forget', title: 'Забыть факт…', group: 'Память', keywords: ['forget', 'удалить', 'стереть'] },
  { id: 'help.keys', title: 'Горячие клавиши', group: 'Справка', keywords: ['shortcuts', 'keys', 'клавиатура'], shortcut: '⌘/' },
  { id: 'help.about', title: 'О программе', group: 'Справка', keywords: ['about', 'версия'] },
]

export const GROUPS: string[] = [...new Set(COMMANDS.map((c) => c.group))]
