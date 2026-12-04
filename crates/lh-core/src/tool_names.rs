//! Display names of tools (change tool-display-names).
//!
//! Every built-in tool has a short Russian and English name and a one-line description. The
//! name is how a person sees the tool on approval cards, in collapsed activity lines and in
//! Telegram: a past-tense phrase for tools that only read («Прочитал файл») and an imperative
//! for tools that change something («Записать файл»), because read tools show up after they
//! ran and the others on a card that asks before they run. MCP tools (`mcp__<server>__<tool>`)
//! are named «<server> · <tool>». An lhd test fails when a registered tool has no entry here,
//! and an lh-core test keeps the desktop copy (`apps/desktop/ui/src/lib/catalog.gen.json`) in
//! sync.

use crate::i18n::Lang;

/// One tool: id, Russian and English names, Russian and English descriptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolName {
    pub id: &'static str,
    pub ru: &'static str,
    pub en: &'static str,
    pub about_ru: &'static str,
    pub about_en: &'static str,
}

const fn n(
    id: &'static str,
    ru: &'static str,
    en: &'static str,
    about_ru: &'static str,
    about_en: &'static str,
) -> ToolName {
    ToolName {
        id,
        ru,
        en,
        about_ru,
        about_en,
    }
}

/// Every built-in tool, sorted by id (checked by a test).
pub const TOOLS: &[ToolName] = &[
    n(
        "calendar_events",
        "Посмотрел календарь",
        "Looked at the calendar",
        "Встречи и события из подключённого календаря за выбранные дни.",
        "Meetings and events from the connected calendar for the chosen days.",
    ),
    n(
        "diagram_data",
        "Подготовил данные для диаграммы",
        "Prepared diagram data",
        "Сроки задач, вехи и структура проекта или цели для диаграммы Ганта или карты.",
        "Task dates, milestones and the structure of a project or goal for a Gantt chart or a map.",
    ),
    n(
        "files_search",
        "Искал в документах",
        "Searched documents",
        "Поиск по словам в проиндексированных документах: Word, Excel, PowerPoint, PDF, тексты.",
        "Word search in indexed documents: Word, Excel, PowerPoint, PDF, text.",
    ),
    n(
        "fs_edit",
        "Изменить файл",
        "Edit a file",
        "Заменяет часть текста в файле; предыдущая версия сохраняется.",
        "Replaces part of the text in a file; the previous version is kept.",
    ),
    n(
        "fs_list",
        "Посмотрел папку",
        "Listed a folder",
        "Список файлов и папок в разрешённой папке.",
        "Files and folders in an allowed folder.",
    ),
    n(
        "fs_read",
        "Прочитал файл",
        "Read a file",
        "Читает текстовый файл из разрешённой папки.",
        "Reads a text file from an allowed folder.",
    ),
    n(
        "fs_search",
        "Искал в файлах",
        "Searched files",
        "Ищет файлы по имени и тексту в разрешённых папках.",
        "Finds files by name and text in allowed folders.",
    ),
    n(
        "fs_write",
        "Записать файл",
        "Write a file",
        "Создаёт или перезаписывает файл; предыдущая версия сохраняется.",
        "Creates or overwrites a file; the previous version is kept.",
    ),
    n(
        "goal_analyze",
        "Разобрал цель",
        "Analyzed a goal",
        "Проверяет цель: понятен ли результат, хватает ли времени, какой следующий шаг.",
        "Checks a goal: is the outcome clear, is there time, what is the next step.",
    ),
    n(
        "goal_checkin",
        "Отметить прогресс по цели",
        "Check in on a goal",
        "Записывает, что сделано по цели, и обновляет прогресс.",
        "Records what was done toward a goal and updates its progress.",
    ),
    n(
        "goal_reflect",
        "Записать выводы по цели",
        "Reflect on a goal",
        "Сохраняет выводы и уроки по цели.",
        "Saves conclusions and lessons for a goal.",
    ),
    n(
        "goals_list",
        "Посмотрел цели",
        "Listed goals",
        "Список целей с прогрессом.",
        "Goals with their progress.",
    ),
    n(
        "inbox_add",
        "Записать во «Входящие»",
        "Add to Inbox",
        "Сохраняет мысль или дело во «Входящие», чтобы разобрать потом.",
        "Saves a thought or a to-do to the Inbox to sort out later.",
    ),
    n(
        "inbox_clarify",
        "Разобрал «Входящие»",
        "Clarified the Inbox",
        "Предлагает, что сделать с записью: задача, проект, напоминание или справка.",
        "Suggests what an item is: a task, a project, a reminder or a reference.",
    ),
    n(
        "inbox_list",
        "Посмотрел «Входящие»",
        "Looked at the Inbox",
        "Неразобранные записи во «Входящих».",
        "Items in the Inbox not yet sorted out.",
    ),
    n(
        "inbox_process",
        "Разобрать «Входящие»",
        "Process the Inbox",
        "Превращает записи во «Входящих» в задачи, проекты и напоминания.",
        "Turns Inbox items into tasks, projects and reminders.",
    ),
    n(
        "interaction_add",
        "Записать встречу",
        "Record a meeting",
        "Отмечает встречу, разговор или сообщение с человеком.",
        "Records a meeting, a talk or a message with a person.",
    ),
    n(
        "memory_forget",
        "Больше не учитывать факт",
        "Forget a fact",
        "Помечает факт в памяти как неактуальный; история сохраняется.",
        "Marks a memory fact as no longer true; its history is kept.",
    ),
    n(
        "memory_remember",
        "Запомнить факт",
        "Remember a fact",
        "Сохраняет факт о вас, ваших предпочтениях или проектах в память.",
        "Saves a fact about you, your preferences or projects to memory.",
    ),
    n(
        "memory_search",
        "Искал в памяти",
        "Searched memory",
        "Ищет в памяти факты, относящиеся к вопросу.",
        "Finds memory facts relevant to the question.",
    ),
    n(
        "note_write",
        "Записать заметку",
        "Write a note",
        "Сохраняет короткую заметку.",
        "Saves a short note.",
    ),
    n(
        "office_edit",
        "Изменить документ",
        "Edit a document",
        "Меняет ячейки, текст или слайды в документе Office; предыдущая версия сохраняется.",
        "Changes cells, text or slides in an Office document; the previous version is kept.",
    ),
    n(
        "office_read",
        "Прочитал документ",
        "Read a document",
        "Читает документ Word, Excel, PowerPoint или PDF с указанием мест.",
        "Reads a Word, Excel, PowerPoint or PDF document with locations.",
    ),
    n(
        "office_search",
        "Искал в документе",
        "Searched a document",
        "Ищет слова внутри одного документа.",
        "Finds words inside one document.",
    ),
    n(
        "people_search",
        "Искал людей",
        "Searched people",
        "Ищет людей по имени, прозвищу или почте.",
        "Finds people by name, alias or email.",
    ),
    n(
        "person_show",
        "Открыл карточку человека",
        "Opened a person",
        "Что известно о человеке: факты, встречи, чего от него ждём.",
        "What is known about a person: facts, meetings, what we wait for.",
    ),
    n(
        "plan_link_propose",
        "Предложил зависимость задач",
        "Suggested a task dependency",
        "Предлагает, что одна задача ждёт другую; на плане связь пунктиром, пока вы её не подтвердите.",
        "Suggests that one task waits for another; the plan shows it dashed until you confirm it.",
    ),
    n(
        "project_create",
        "Создать проект",
        "Create a project",
        "Создаёт папку проекта по шаблону.",
        "Creates a project folder from a template.",
    ),
    n(
        "project_list",
        "Посмотрел проекты",
        "Listed projects",
        "Список проектов и их папок.",
        "Projects and their folders.",
    ),
    n(
        "reminder_add",
        "Поставить напоминание",
        "Set a reminder",
        "Напомнит в указанное время уведомлением на Mac или в Telegram.",
        "Reminds at the given time with a Mac or Telegram notification.",
    ),
    n(
        "settings_change",
        "Изменить настройки",
        "Change settings",
        "Меняет настройку или включает и выключает модуль.",
        "Changes a setting or turns a module on or off.",
    ),
    n(
        "settings_get",
        "Прочитал настройки",
        "Read settings",
        "Текущие настройки и включённые модули.",
        "Current settings and enabled modules.",
    ),
    n(
        "shell_read",
        "Посмотрел командой",
        "Looked with a command",
        "Выполняет команду только для чтения в песочнице.",
        "Runs a read-only command in a sandbox.",
    ),
    n(
        "shell_run",
        "Выполнить команду",
        "Run a command",
        "Выполняет команду в Терминале в песочнице.",
        "Runs a terminal command in a sandbox.",
    ),
    n(
        "skill_read",
        "Прочитал навык",
        "Read a skill",
        "Читает инструкции установленного навыка.",
        "Reads the instructions of an installed skill.",
    ),
    n(
        "speak",
        "Озвучил текст",
        "Read text aloud",
        "Читает текст вслух системным голосом этого компьютера, только по просьбе.",
        "Reads text aloud with this computer's system voice, only when asked.",
    ),
    n(
        "task_add",
        "Добавить задачу",
        "Add a task",
        "Добавляет задачу в список дел, можно со сроком и проектом.",
        "Adds a task to the list, optionally with a date and a project.",
    ),
    n(
        "task_update",
        "Изменить задачу",
        "Change a task",
        "Меняет задачу: срок, проект, статус или отмечает выполненной.",
        "Changes a task: date, project, status, or marks it done.",
    ),
    n(
        "tasks_list",
        "Посмотрел задачи",
        "Listed tasks",
        "Список задач с фильтрами.",
        "Tasks with filters.",
    ),
    n(
        "tasks_now",
        "Выбрал следующие действия",
        "Picked next actions",
        "Что можно сделать сейчас с учётом места, времени и сил.",
        "What can be done now given place, time and energy.",
    ),
    n(
        "time_add",
        "Посчитал дату",
        "Added to a date",
        "Прибавляет к дате дни, недели или месяцы.",
        "Adds days, weeks or months to a date.",
    ),
    n(
        "time_calendar",
        "Посмотрел календарь дат",
        "Looked at a date calendar",
        "Дни недели и даты месяца.",
        "Weekdays and dates of a month.",
    ),
    n(
        "time_diff",
        "Посчитал интервал",
        "Counted an interval",
        "Сколько времени между двумя датами.",
        "How much time lies between two dates.",
    ),
    n(
        "time_now",
        "Узнал время",
        "Checked the time",
        "Текущие дата, время и часовой пояс.",
        "Current date, time and time zone.",
    ),
    n(
        "time_resolve",
        "Посчитал дату",
        "Worked out a date",
        "Переводит «в пятницу», «через неделю» в точную дату.",
        "Turns «on Friday», «in a week» into an exact date.",
    ),
    n(
        "web_fetch",
        "Открыл страницу",
        "Opened a web page",
        "Загружает страницу из интернета и читает её текст.",
        "Downloads a web page and reads its text.",
    ),
];

/// The catalog entry of a built-in tool.
pub fn get(id: &str) -> Option<&'static ToolName> {
    TOOLS.iter().find(|t| t.id == id)
}

/// `(server, tool)` of an MCP tool name `mcp__<server>__<tool>`.
pub fn mcp_parts(id: &str) -> Option<(&str, &str)> {
    let rest = id.strip_prefix("mcp__")?;
    let (server, tool) = rest.split_once("__")?;
    (!server.is_empty() && !tool.is_empty()).then_some((server, tool))
}

/// How a person sees the tool: the catalog name, «<server> · <tool>» for MCP tools, else the
/// id itself (a tool the catalog does not know yet; the lhd test prevents this for built-ins).
pub fn title(lang: Lang, id: &str) -> String {
    if let Some(t) = get(id) {
        return match lang {
            Lang::Ru => t.ru,
            Lang::En => t.en,
        }
        .to_string();
    }
    if let Some((server, tool)) = mcp_parts(id) {
        return format!("{server} · {}", tool.replace('_', " "));
    }
    id.to_string()
}

/// One-line description of a built-in tool.
pub fn about(lang: Lang, id: &str) -> Option<&'static str> {
    get(id).map(|t| match lang {
        Lang::Ru => t.about_ru,
        Lang::En => t.about_en,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_sorted_unique_and_complete() {
        let ids: Vec<&str> = TOOLS.iter().map(|t| t.id).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(ids, sorted, "TOOLS must be sorted by id without duplicates");
        for t in TOOLS {
            for s in [t.ru, t.en, t.about_ru, t.about_en] {
                assert!(!s.trim().is_empty(), "{}: empty text", t.id);
            }
            assert!(
                t.ru.chars().any(|c| matches!(c, 'а'..='я' | 'А'..='Я')),
                "{}: Russian name without Cyrillic",
                t.id
            );
        }
    }

    #[test]
    fn titles_of_built_in_mcp_and_unknown_tools() {
        assert_eq!(title(Lang::Ru, "reminder_add"), "Поставить напоминание");
        assert_eq!(title(Lang::En, "reminder_add"), "Set a reminder");
        assert_eq!(title(Lang::Ru, "mcp__github__get_me"), "github · get me");
        assert_eq!(title(Lang::Ru, "mcp__x"), "mcp__x");
        assert_eq!(title(Lang::Ru, "brand_new"), "brand_new");
        assert!(about(Lang::Ru, "goal_checkin").is_some());
        assert_eq!(about(Lang::Ru, "mcp__github__get_me"), None);
    }
}
