// The ⌘K command registry. Screens that do not exist yet say they come later.

import type { Command } from '@/lib/types'

export const COMMANDS: Command[] = [
  { id: 'go.home', title: 'Главная', group: 'Перейти', keywords: ['home', 'начало'] },
  { id: 'go.today', title: 'Сегодня', group: 'Перейти', keywords: ['today', 'день'] },
  { id: 'go.inbox', title: 'Входящие', group: 'Перейти', keywords: ['inbox', 'разобрать'] },
  { id: 'go.actions', title: 'Действия', group: 'Перейти', keywords: ['actions', 'задачи', 'дела'] },
  { id: 'go.review', title: 'Еженедельный обзор', group: 'Перейти', keywords: ['review', 'обзор', 'неделя'] },
  { id: 'go.chat', title: 'Чат', group: 'Перейти', keywords: ['chat', 'агент', 'спросить'] },
  { id: 'go.projects', title: 'Проекты', group: 'Перейти', keywords: ['projects', 'папки', 'workspace'] },
  { id: 'go.search', title: 'Поиск по документам', group: 'Перейти', keywords: ['search', 'найти', 'документы', 'файлы', 'таблицы'] },
  { id: 'go.people', title: 'Люди', group: 'Перейти', keywords: ['people', 'люди', 'контакты', 'встречи', 'persons', 'crm'] },
  { id: 'go.memory', title: 'Память', group: 'Перейти', keywords: ['memory', 'факты'] },
  { id: 'go.settings', title: 'Настройки', group: 'Перейти', keywords: ['settings', 'параметры'] },
  { id: 'go.legacy', title: 'Старый интерфейс', group: 'Перейти', keywords: ['legacy', 'old', 'прежний'] },
  { id: 'go.components', title: 'Компоненты', group: 'Перейти', keywords: ['components', 'дизайн', 'storybook'] },
  { id: 'go.activity', title: 'Активность', group: 'Расширенный', keywords: ['activity', 'trace', 'трасса', 'журнал'] },
  { id: 'go.models', title: 'Модели и расход', group: 'Расширенный', keywords: ['models', 'usage', 'cost', 'токены', 'стоимость'] },
  { id: 'go.permissions', title: 'Разрешения', group: 'Расширенный', keywords: ['permissions', 'allowlist', 'инструменты'] },
  { id: 'go.mcp', title: 'Журнал MCP', group: 'Расширенный', keywords: ['mcp', 'log', 'claude', 'cursor'] },
  { id: 'go.extensions', title: 'Расширения', group: 'Расширенный', keywords: ['skills', 'навыки', 'mcp', 'серверы', 'routing', 'маршрутизация', 'бюджет', 'budget'] },
  { id: 'go.memdebug', title: 'Отладка памяти', group: 'Расширенный', keywords: ['memory', 'debug', 'search', 'rrf', 'поиск'] },
  { id: 'chats.archive', title: 'Архив разговоров', group: 'Перейти', keywords: ['archive', 'чаты', 'архивные', 'разговоры'] },
  { id: 'new.chat', title: 'Новый чат', group: 'Создать', keywords: ['chat', 'разговор', 'ветка'], shortcut: '⌘N' },
  { id: 'new.task', title: 'Новая задача', group: 'Создать', keywords: ['task', 'добавить', 'захват'] },
  { id: 'new.fact', title: 'Запомнить факт', group: 'Создать', keywords: ['remember', 'память'] },
  { id: 'view.mode', title: 'Расширенный режим', group: 'Вид', keywords: ['advanced', 'extended', 'pro', 'подробно', 'простой'] },
  { id: 'view.sidebar', title: 'Скрыть или показать боковую панель', group: 'Вид', keywords: ['sidebar', 'панель'], shortcut: '⌘\\' },
  { id: 'view.theme.system', title: 'Тема: как в системе', group: 'Вид', keywords: ['theme', 'system', 'auto'] },
  { id: 'view.theme.light', title: 'Тема: светлая', group: 'Вид', keywords: ['theme', 'light'] },
  { id: 'view.theme.dark', title: 'Тема: тёмная', group: 'Вид', keywords: ['theme', 'dark', 'ночь'] },
  { id: 'setup.wizard', title: 'Настроить заново', group: 'Настройка', keywords: ['мастер', 'первый запуск', 'onboarding', 'setup', 'wizard'] },
  { id: 'setup.update', title: 'Обновить службу', group: 'Настройка', keywords: ['служба', 'версия', 'update', 'service', 'lhd'] },
  { id: 'setup.keys', title: 'Ключи и Telegram', group: 'Настройка', keywords: ['секрет', 'токен', 'бот', 'key', 'secret', 'telegram', 'qr'] },
  { id: 'help.about', title: 'О программе', group: 'Справка', keywords: ['about', 'версия'] },
]

/** Screens of the "Productivity and goals" module: offered only while it is on. */
export const PRODUCTIVITY_COMMANDS = ['go.today', 'go.inbox', 'go.actions', 'go.review', 'new.task']

export const GROUPS: string[] = [...new Set(COMMANDS.map((c) => c.group))]
