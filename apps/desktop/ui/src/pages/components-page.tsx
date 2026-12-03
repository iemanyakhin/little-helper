import { Bell, Inbox, Info, Plus, Settings, Sun } from 'lucide-react'
import { useState, type ReactNode } from 'react'
import { Extended, useMode } from '@/app/mode'
import { COMMANDS, GROUPS } from '@/app/commands'
import { THEMES, useTheme, type Theme } from '@/app/theme'
import { ApprovalCard } from '@/components/lh/approval-card'
import { MessageBubble } from '@/components/lh/message-bubble'
import { PrivacyBadge } from '@/components/lh/privacy-badge'
import { Sidebar, SidebarItem, SidebarLayout, SidebarSection, StatusBar } from '@/components/lh/sidebar-layout'
import { ToolCallLine } from '@/components/lh/tool-call-line'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card'
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from '@/components/ui/command'
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Kbd } from '@/components/ui/kbd'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Skeleton } from '@/components/ui/skeleton'
import { Switch } from '@/components/ui/switch'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { Textarea } from '@/components/ui/textarea'
import { toast } from '@/components/ui/toast'
import { WithTooltip } from '@/components/ui/tooltip'
import { fuzzyScore } from '@/lib/fuzzy'
import type { Approval, Decision, ToolCall } from '@/lib/types'
import { t } from '@/strings'

// «Компоненты»: a storybook-like dev page. Every component of the design system with its
// variants; theme and mode switch in place (spec: design-system, Component set).

/** Section titles, one per component of the spec's list (checked by a test). */
export const GALLERY_SECTIONS = [
  'Button',
  'Input',
  'Textarea',
  'Select',
  'Switch',
  'Dialog',
  'Popover',
  'Tooltip',
  'Command palette',
  'Tabs',
  'Badge',
  'Card',
  'Toast',
  'Skeleton',
  'ScrollArea',
  'Sidebar layout',
  'Approval card',
  'Tool-call line',
  'Message bubble',
] as const
type SectionName = (typeof GALLERY_SECTIONS)[number]

const slug = (s: string) => s.toLowerCase().replace(/[^a-z]+/g, '-')

function Section({ name, note, children }: { name: SectionName; note?: string; children: ReactNode }) {
  return (
    <section aria-labelledby={`c-${slug(name)}`} data-testid="gallery-section" className="border-t border-line py-6">
      <h2 id={`c-${slug(name)}`} className="m-0 text-title-sm font-semibold">
        {name}
      </h2>
      {note && <p className="mt-0.5 mb-0 text-small text-fg-2">{note}</p>}
      <div className="mt-3 flex flex-col items-start gap-3">{children}</div>
    </section>
  )
}

const Row = ({ children }: { children: ReactNode }) => <div className="flex flex-wrap items-center gap-2">{children}</div>

const TOOLS: ToolCall[] = [
  {
    id: 'tc1',
    name: 'memory_search',
    label: 'Ищу в памяти',
    summary: '2 источника',
    detail: 'Нашёл факты «План на неделю» и «Созвон по пятницам».',
    args: '{"query":"план на неделю","limit":5}',
    status: 'done',
    ms: 142,
  },
  { id: 'tc2', name: 'fs_read', label: 'Читаю notes/plan.md', status: 'running' },
  { id: 'tc3', name: 'web_fetch', label: 'Открываю страницу', summary: 'сайт не ответил', status: 'error', ms: 10012 },
]

const APPROVALS: Approval[] = [
  {
    id: 'ap1',
    title: 'Изменить файл notes/plan.md',
    skill: 'Файлы',
    dest: t.privacyLocal,
    reversible: true,
    path: 'notes/plan.md',
    diff: [
      { kind: 'ctx', text: '## Неделя 49' },
      { kind: 'del', text: '- созвон в четверг' },
      { kind: 'add', text: '- созвон в пятницу, 11:00' },
    ],
    args: '{"path":"notes/plan.md","edits":[{"line":2,"text":"- созвон в пятницу, 11:00"}]}',
    rule: 'fs_write: всегда спрашивать',
    status: 'pending',
  },
  {
    id: 'ap2',
    title: 'Выполнить команду rm -rf build/',
    skill: 'Терминал',
    dest: t.privacyLocal,
    reversible: false,
    args: '{"command":"rm -rf build/","cwd":"~/Projects/site"}',
    rule: 'shell: всегда спрашивать',
    status: 'pending',
  },
]

const DECIDED: Record<Decision, Approval['status']> = { allow: 'allowed', deny: 'denied', 'allow-thread': 'allowed', 'allow-project': 'allowed-project' }

function ApprovalDemo() {
  const [items, setItems] = useState(APPROVALS)
  const decide = (id: string, d: Decision) => {
    setItems((list) => list.map((a) => (a.id === id ? { ...a, status: DECIDED[d] } : a)))
    toast({ title: d === 'deny' ? t.approvalDenied : t.approvalAllowed })
  }
  return (
    <div className="flex w-full max-w-(--lh-size-chat-max) flex-col gap-4">
      {items.map((a) => (
        <ApprovalCard key={a.id} approval={a} onDecide={decide} />
      ))}
      <ApprovalCard approval={{ ...APPROVALS[0], id: 'ap3', status: 'auto' }} onDecide={decide} />
      <Button size="sm" variant="ghost" onClick={() => setItems(APPROVALS)}>
        Сбросить
      </Button>
    </div>
  )
}

const THEME_LABEL: Record<Theme, string> = { system: t.themeSystem, light: t.themeLight, dark: t.themeDark }

export function ComponentsPage() {
  const [theme, setTheme] = useTheme()
  const [mode, setMode] = useMode()
  const [notify, setNotify] = useState(true)

  return (
    <div className="mx-auto max-w-[960px] px-8 pt-7 pb-12">
      <div className="mb-2 flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="m-0 text-title font-semibold">{t.navComponents}</h1>
          <p className="mt-1 mb-0 text-fg-2">
            Токены — <code className="font-mono text-small">docs/design/tokens/tokens.json</code>. Тема и режим
            меняются на месте.
          </p>
        </div>
        <div className="flex items-center gap-4">
          <label className="flex items-center gap-2 text-fg-2">
            {t.themeLabel}
            <Select value={theme} onValueChange={(v) => setTheme(v as Theme)}>
              <SelectTrigger aria-label={t.themeLabel} className="w-40" data-testid="theme-select">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {THEMES.map((th) => (
                  <SelectItem key={th} value={th}>
                    {THEME_LABEL[th]}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </label>
          <label className="flex items-center gap-2 text-fg-2">
            {t.modeLabel}
            <Switch checked={mode === 'extended'} onCheckedChange={(on) => setMode(on ? 'extended' : 'simple')} />
          </label>
        </div>
      </div>
      <Extended>
        <p className="m-0 mb-2 text-small text-fg-2" data-testid="extended-note">
          Расширенный режим: добавлены длительность и аргументы инструментов, сырые аргументы подтверждений, модель и
          стоимость ответа, строка состояния.
        </p>
      </Extended>

      <Section name="Button" note="Основная кнопка — одна на экран. 28 px, маленькая — 24 px.">
        <Row>
          <Button variant="primary">Сохранить</Button>
          <Button>Отмена</Button>
          <Button variant="ghost">Подробнее</Button>
          <Button variant="danger">Забыть факт</Button>
          <Button variant="link">Ссылка</Button>
          <Button disabled>Недоступно</Button>
        </Row>
        <Row>
          <Button size="sm" variant="primary">
            <Plus aria-hidden /> Добавить
          </Button>
          <Button size="sm">Маленькая</Button>
          <Button size="icon" variant="ghost" aria-label="Настройки">
            <Settings aria-hidden />
          </Button>
        </Row>
      </Section>

      <Section name="Input">
        <div className="grid w-80 gap-1">
          <label htmlFor="g-input" className="text-small text-fg-2">
            Имя
          </label>
          <Input id="g-input" placeholder="Например, Игорь" />
        </div>
        <div className="grid w-80 gap-1">
          <label htmlFor="g-input-bad" className="text-small text-fg-2">
            Время напоминания
          </label>
          <Input id="g-input-bad" defaultValue="25:00" aria-invalid aria-describedby="g-input-bad-err" />
          <span id="g-input-bad-err" className="text-small text-danger-fg">
            Нет такого времени: часы от 00 до 23
          </span>
        </div>
      </Section>

      <Section name="Textarea" note="Растёт по содержимому.">
        <Textarea aria-label="Сообщение" className="w-96" placeholder="Спросите или поручите что-нибудь…" />
      </Section>

      <Section name="Select">
        <Select defaultValue="auto">
          <SelectTrigger aria-label="Модель" className="w-56">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="auto">Автоматически</SelectItem>
            <SelectItem value="local">На устройстве (qwen3:8b)</SelectItem>
            <SelectItem value="cloud">Облако (ChatGPT)</SelectItem>
          </SelectContent>
        </Select>
      </Section>

      <Section name="Switch">
        <label className="flex items-center gap-2">
          <Switch checked={notify} onCheckedChange={setNotify} />
          Уведомления
        </label>
        <label className="flex items-center gap-2 text-fg-2">
          <Switch disabled />
          Недоступно
        </label>
      </Section>

      <Section name="Dialog" note="Фокус заперт внутри, Esc закрывает, фокус возвращается на кнопку.">
        <Dialog>
          <DialogTrigger asChild>
            <Button>Стереть всю память…</Button>
          </DialogTrigger>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>Стереть всю память?</DialogTitle>
              <DialogDescription>Факты, связи и история изменений будут удалены. Бэкап останется.</DialogDescription>
            </DialogHeader>
            <DialogFooter>
              <DialogClose asChild>
                <Button>Отмена</Button>
              </DialogClose>
              <DialogClose asChild>
                <Button variant="danger">Стереть</Button>
              </DialogClose>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      </Section>

      <Section name="Popover">
        <Popover>
          <PopoverTrigger asChild>
            <Button>
              <Info aria-hidden /> Почему этот ответ?
            </Button>
          </PopoverTrigger>
          <PopoverContent>
            <p className="m-0 font-medium">Использованы факты</p>
            <ul className="mt-1 mb-0 pl-5 text-fg-2">
              <li>Созвон по пятницам</li>
              <li>План на неделю</li>
            </ul>
          </PopoverContent>
        </Popover>
      </Section>

      <Section name="Tooltip" note="Только дополнение: смысл не прячется в подсказке.">
        <Row>
          <WithTooltip label="Новые входящие">
            <Button size="icon" variant="ghost" aria-label="Входящие">
              <Inbox aria-hidden />
            </Button>
          </WithTooltip>
          <WithTooltip label="Тема">
            <Button size="icon" variant="ghost" aria-label="Тема">
              <Sun aria-hidden />
            </Button>
          </WithTooltip>
        </Row>
      </Section>

      <Section name="Command palette" note="⌘K в любом месте. Поиск понимает другую раскладку: «ctujlyz» → «Сегодня».">
        <div className="w-full max-w-[560px] rounded-lg border border-line shadow-1">
          <Command filter={fuzzyScore} loop label={t.paletteTitle}>
            <CommandInput placeholder={t.palettePlaceholder} aria-label={t.palettePlaceholder} />
            <CommandList className="max-h-56">
              <CommandEmpty>{t.paletteEmpty}</CommandEmpty>
              {GROUPS.map((g) => (
                <CommandGroup key={g} heading={g}>
                  {COMMANDS.filter((c) => c.group === g).map((c) => (
                    <CommandItem key={c.id} value={c.title} keywords={c.keywords}>
                      {c.title}
                      {c.shortcut && <CommandShortcut>{c.shortcut}</CommandShortcut>}
                    </CommandItem>
                  ))}
                </CommandGroup>
              ))}
            </CommandList>
          </Command>
        </div>
      </Section>

      <Section name="Tabs">
        <Tabs defaultValue="facts" className="w-96">
          <TabsList>
            <TabsTrigger value="facts">Факты</TabsTrigger>
            <TabsTrigger value="proposed">Предложено</TabsTrigger>
            <TabsTrigger value="history">История</TabsTrigger>
          </TabsList>
          <TabsContent value="facts">Список фактов.</TabsContent>
          <TabsContent value="proposed">Агент предлагает запомнить 3 факта.</TabsContent>
          <TabsContent value="history">Вы исправили: «созвон в пятницу».</TabsContent>
        </Tabs>
      </Section>

      <Section name="Badge" note="Статус всегда с текстом, не только цветом.">
        <Row>
          <Badge>черновик</Badge>
          <Badge variant="success">готово</Badge>
          <Badge variant="warning">ждёт</Badge>
          <Badge variant="danger">ошибка</Badge>
          <Badge variant="info">новое</Badge>
          <Badge variant="outline">3</Badge>
          <PrivacyBadge privacy="local" />
          <PrivacyBadge privacy="cloud" />
        </Row>
      </Section>

      <Section name="Card">
        <Card className="w-96">
          <CardHeader>
            <CardTitle>Пробежать полумарафон</CardTitle>
            <CardDescription>Следующий шаг: длинная пробежка 14 км в субботу</CardDescription>
          </CardHeader>
          <Row>
            <Badge variant="success">по плану</Badge>
            <span className="text-small text-fg-2 tabular">62 %</span>
          </Row>
          <CardFooter>
            <Button size="sm">Открыть</Button>
          </CardFooter>
        </Card>
      </Section>

      <Section name="Toast" note="Внизу справа; F8 — перейти к уведомлениям.">
        <Row>
          <Button onClick={() => toast({ title: 'Факт сохранён', description: 'Созвон по пятницам, 11:00' })}>
            <Bell aria-hidden /> Показать тост
          </Button>
          <Button onClick={() => toast({ title: 'Не удалось сохранить', variant: 'danger' })}>Тост с ошибкой</Button>
        </Row>
      </Section>

      <Section name="Skeleton">
        <div role="status" className="flex w-80 flex-col gap-2" aria-busy="true" aria-label="Загрузка">
          <Skeleton className="h-4 w-3/4" />
          <Skeleton className="h-4 w-full" />
          <Skeleton className="h-4 w-1/2" />
        </div>
      </Section>

      <Section name="ScrollArea">
        <ScrollArea className="h-32 w-80 rounded-md border border-line">
          <ul className="m-0 list-none p-3">
            {Array.from({ length: 20 }, (_, i) => (
              <li key={i} className="py-0.5">
                Сообщение {i + 1}
              </li>
            ))}
          </ul>
        </ScrollArea>
      </Section>

      <Section name="Sidebar layout" note="Строка состояния появляется только в Расширенном режиме.">
        <div className="h-56 w-full overflow-hidden rounded-md border border-line">
          <SidebarLayout
            sidebar={
              <Sidebar label="Пример навигации">
                <SidebarItem href="#/components" current icon={<Sun aria-hidden />}>
                  Сегодня
                </SidebarItem>
                <SidebarItem href="#/components" icon={<Inbox aria-hidden />} count={<span className="count">4</span>}>
                  Входящие
                </SidebarItem>
                <SidebarSection title="Проекты">
                  <SidebarItem href="#/components">Ремонт</SidebarItem>
                </SidebarSection>
              </Sidebar>
            }
            statusBar={
              <StatusBar>
                <span>lhd ✓</span>
                <span>gpt-6-luna</span>
              </StatusBar>
            }
          >
            <div className="p-4 text-fg-2">Контент</div>
          </SidebarLayout>
        </div>
      </Section>

      <Section name="Approval card" note="Фокус в карточке: ⌘Enter — разрешить, Esc — отклонить.">
        <ApprovalDemo />
      </Section>

      <Section name="Tool-call line" note="Свёрнута в одну строку; подробности — по клику.">
        <div className="flex flex-col gap-1">
          {TOOLS.map((tc) => (
            <ToolCallLine key={tc.id} tool={tc} />
          ))}
        </div>
      </Section>

      <Section name="Message bubble">
        <div className="flex w-full max-w-(--lh-size-chat-max) flex-col gap-5">
          <MessageBubble role="user">Перенеси созвон на пятницу и обнови план</MessageBubble>
          <MessageBubble
            role="assistant"
            meta={{ time: '14:32', privacy: 'cloud', model: 'gpt-6-luna', tokens: 1240, cost: '0,02 $' }}
          >
            Готово: созвон в пятницу в 11:00, план обновлён.
          </MessageBubble>
          <MessageBubble role="assistant" streaming meta={{ privacy: 'local' }}>
            Ищу свободное время на следующей неделе
          </MessageBubble>
          <MessageBubble role="assistant" error="Ответ не завершён: служба перезапустилась">
            Начинаю…
          </MessageBubble>
          <p className="m-0 text-small text-fg-2">
            <Kbd>⌘K</Kbd> «Расширенный режим» показывает модель и стоимость.
          </p>
        </div>
      </Section>
    </div>
  )
}
