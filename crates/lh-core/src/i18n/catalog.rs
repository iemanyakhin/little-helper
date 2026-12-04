//! The message catalog: `(key, Russian, English)`. Placeholders are `{name}`; both languages
//! of a key must use the same placeholders (checked by tests). Keys are grouped by where the
//! text is shown: `time.*` (lh-time questions), `approval.*` (approval cards), `module.*`
//! (module registry), `error.*` (error hints), `telegram.*` (bot replies), `brief.*` (the plain
//! morning brief), `cli.*` (the `lh` command line).

pub const MESSAGES: &[(&str, &str, &str)] = &[
    // ---- lh-time: clarifying questions for ambiguous dates
    (
        "time.q.which_one",
        "Какой из вариантов?",
        "Which one did you mean?",
    ),
    (
        "time.q.morning_or_evening",
        "Утром или вечером?",
        "Morning or evening?",
    ),
    (
        "time.q.today_or_week",
        "Сегодня или через неделю?",
        "Today or a week from today?",
    ),
    (
        "time.q.passed_or_coming",
        "Тот день, что уже прошёл на этой неделе, или ближайший?",
        "The day that already passed this week, or the coming one?",
    ),
    (
        "time.q.coming_or_next_week",
        "Ближайший или тот, что на следующей календарной неделе?",
        "This coming one or the one in next calendar week?",
    ),
    (
        "time.q.recent_or_last_week",
        "Последний прошедший или тот, что на прошлой календарной неделе?",
        "The most recent one or the one in last calendar week?",
    ),
    (
        "time.q.weekend_or_after",
        "Ближайшие выходные или следующие?",
        "This coming weekend or the one after?",
    ),
    // ---- done actions (change undoable-actions): one line after a change, with «Отменить»
    (
        "done.inbox_add",
        "Записал во «Входящие»: {text}",
        "Added to the Inbox: {text}",
    ),
    (
        "done.task_add",
        "Добавил дело «{title}»",
        "Added the task «{title}»",
    ),
    (
        "done.task_complete",
        "Отметил сделанным: «{title}»",
        "Marked done: «{title}»",
    ),
    (
        "done.task_update",
        "Изменил дело «{title}»",
        "Changed the task «{title}»",
    ),
    (
        "done.reminder_add",
        "Напомню {when}: {text}",
        "I'll remind you {when}: {text}",
    ),
    (
        "done.goal_checkin",
        "Отметил прогресс: {goal}",
        "Recorded progress: {goal}",
    ),
    (
        "done.interaction_add",
        "Записал встречу: {people}",
        "Recorded the meeting: {people}",
    ),
    ("done.remember", "Запомнил: {text}", "Remembered: {text}"),
    (
        "done.remember_dup",
        "Уже помню: {text}",
        "Already remembered: {text}",
    ),
    (
        "done.remember_suggested",
        "Предложил запомнить: {text}",
        "Suggested to remember: {text}",
    ),
    (
        "done.forget",
        "Больше не учитываю: {text}",
        "No longer used: {text}",
    ),
    (
        "done.office_edit",
        "Изменил документ {name}",
        "Edited the document {name}",
    ),
    ("telegram.undo", "Отменить", "Undo"),
    ("telegram.undone", "↩ Отменено", "↩ Undone"),
    (
        "telegram.undo_failed",
        "Отменить не получилось",
        "Could not undo",
    ),
    (
        "telegram.answer_question",
        "Это вопрос — ответить",
        "It's a question — answer",
    ),
    (
        "telegram.greeting",
        "Пишите сюда мысли и дела — они попадут во «Входящие». Чтобы спросить помощника, начните с «?», например: «? что у меня завтра». Команды — по «/».",
        "Write thoughts and to-dos here: they go to the Inbox. To ask the assistant, start with «?», e.g. «? what do I have tomorrow». Commands: type «/».",
    ),
    (
        "telegram.cmd.chat",
        "Чат с помощником: on или off",
        "Chat with the assistant: on or off",
    ),
    (
        "telegram.cmd.capture",
        "Записать мысль во «Входящие»",
        "Capture a thought to the Inbox",
    ),
    (
        "telegram.cmd.inbox",
        "Что во «Входящих»",
        "What is in the Inbox",
    ),
    ("telegram.cmd.brief", "Сводка на сегодня", "Today's brief"),
    ("telegram.cmd.stop", "Остановить ответ", "Stop the answer"),
    ("telegram.cmd.help", "Как пользоваться", "How to use"),
    // ---- approval cards
    (
        "approval.reason.untrusted",
        "После чтения файла или страницы каждое внешнее действие подтверждается — защита от подсказок в документах. «Разрешать в этом разговоре» здесь не действует.",
        "After a file or page was read, every external action is confirmed: this protects against instructions hidden in documents. \"Allow for this thread\" does not apply here.",
    ),
    (
        "approval.reason.project_shell_read",
        "В настройках проекта чтение командами требует подтверждения (policy.shell_read: ask).",
        "This project's settings require confirmation for read-only commands (policy.shell_read: ask).",
    ),
    (
        "approval.inbox_add",
        "Добавить во «Входящие»: {text}",
        "Add to Inbox: {text}",
    ),
    (
        "approval.suggested_date",
        "предполагаемый срок: {date} («{phrase}»)",
        "suggested date: {date} (\"{phrase}\")",
    ),
    (
        "approval.task_add",
        "Добавить задачу: {title}",
        "Add task: {title}",
    ),
    (
        "approval.task_complete",
        "Завершить задачу: {title}",
        "Complete task: {title}",
    ),
    (
        "approval.task_move",
        "Перенести задачу в список «{list}»{who}: {title}",
        "Move task to {list}{who}: {title}",
    ),
    (
        "approval.task_hide",
        "Скрыть задачу до {date}: {title}",
        "Hide task until {date}: {title}",
    ),
    (
        "approval.task_unhide",
        "Снова показывать задачу (без даты скрытия): {title}",
        "Show task again (no defer date): {title}",
    ),
    (
        "approval.task_edit",
        "Изменить задачу: {title}",
        "Edit task: {title}",
    ),
    (
        "approval.thread_project",
        "{outcome} (проект этого чата)",
        "{outcome} (the thread's project)",
    ),
    ("field.list", "список", "list"),
    ("list.next", "Следующие действия", "next"),
    ("list.waiting", "Ожидание", "waiting"),
    ("list.someday", "Когда-нибудь", "someday"),
    ("list.reference", "Справочное", "reference"),
    ("field.context", "контекст", "context"),
    ("field.project", "проект", "project"),
    ("field.due", "срок", "due"),
    ("field.hidden_until", "скрыто до", "hidden until"),
    ("field.waiting_on", "ждём от", "waiting on"),
    ("field.energy", "энергия", "energy"),
    ("field.estimate", "оценка", "estimate"),
    ("field.title", "название", "title"),
    ("field.kind", "вид", "kind"),
    ("field.next_action", "следующее действие", "next action"),
    ("field.note", "заметка", "note"),
    ("value.minutes", "{n} мин", "{n} min"),
    ("value.none", "нет", "none"),
    ("value.not_set", "(не задано)", "(not set)"),
    ("value.done_now", " (сразу сделано)", " (done now)"),
    ("value.one_of", "один из: {list}", "one of {list}"),
    (
        "value.one_of_to_clarify",
        "один из: {list} (уточнить)",
        "one of {list} (to clarify)",
    ),
    (
        "approval.inbox_process",
        "Разобрать запись из «Входящих»: {text}",
        "Process Inbox item: {text}",
    ),
    ("approval.part", "Часть {n}:", "Part {n}:"),
    (
        "approval.settings",
        "Изменить настройки:",
        "Change settings:",
    ),
    ("approval.turns_on", "Включается", "Turns on"),
    ("approval.turns_off", "Выключается", "Turns off"),
    (
        "approval.goal_checkin",
        "Отметка по цели: {title}",
        "Goal check-in: {title}",
    ),
    (
        "approval.goal_progress",
        "прогресс цели (посчитан кодом): {from}% → {to}%",
        "goal progress (computed): {from}% → {to}%",
    ),
    ("approval.kr_done", "выполнен", "done"),
    ("approval.kr_open", "не выполнен", "open"),
    (
        "approval.goal_reflection",
        "Сохранить рефлексию по цели «{title}»:",
        "Save a reflection on «{title}»:",
    ),
    ("approval.remember", "Запомнить: {text}", "Remember: {text}"),
    ("approval.remember_kind", "вид: {kind}", "kind: {kind}"),
    (
        "approval.remember_about",
        "; о чём: {list}",
        "; about: {list}",
    ),
    (
        "approval.remember_person",
        "; приватный факт о человеке «{name}» (в «Людях»)",
        "; a private fact about «{name}» (in People)",
    ),
    (
        "approval.remember_people",
        "; о другом человеке — сохранится приватно",
        "; about another person — stored as private",
    ),
    (
        "approval.remember_project",
        "; в памяти проекта «{name}»",
        "; in the memory of project «{name}»",
    ),
    (
        "approval.forget",
        "Больше не учитывать: {text}",
        "Forget: {text}",
    ),
    (
        "approval.project_create",
        "Создать проект «{name}» по шаблону {template} в папке {path}",
        "Create project «{name}» from template {template} in {path}",
    ),
    (
        "approval.project_post_create",
        "После создания выполнятся команды: {list}",
        "After creating, these commands run: {list}",
    ),
    (
        "approval.project_git_template",
        "Шаблон загрузится из git; его команды после создания не выполнятся без отдельного подтверждения",
        "The template is fetched from git; its post-create commands will not run without a separate approval",
    ),
    // ---- error hints (the code stays as is; spec: localization)
    (
        "error.module_disabled",
        "Модуль «Продуктивность и цели» или нужная его часть выключены. Включите: Настройки → Модули, или lh module enable productivity (часть: lh settings set modules.productivity.<часть> true)",
        "The «Productivity and goals» module or the needed part of it is off. Turn it on: Settings → Modules, or lh module enable productivity (a part: lh settings set modules.productivity.<part> true)",
    ),
    (
        "error.no_model",
        "Модель не выбрана. Выберите модель по умолчанию: Настройки → Модели или lh models default <провайдер/модель>",
        "No model is set. Choose the default model: Settings → Models or lh models default <provider/model>",
    ),
    (
        "error.chat_no_model",
        "Модель не указана, а модель по умолчанию не задана: передайте модель (например, lh chat -m chatgpt/gpt-6-luna) или добавьте `default_model: <провайдер>/<модель>` в {path} (lh models default <провайдер/модель>)",
        "no model given and `default_model` is not set; pass a model (e.g. `lh chat -m chatgpt/gpt-6-luna`) or add `default_model: <provider>/<model>` to {path}",
    ),
    (
        "error.projects_module_off",
        "Проекты — часть модуля «Продуктивность и цели», а он выключен",
        "projects belong to the productivity module, which is off",
    ),
    // ---- Telegram bot replies
    (
        "telegram.help",
        "Я Little Helper. Отправьте мне мысль или дело — сохраню во «Входящие».\n\nСпросить ассистента: начните сообщение с «?», например «? что у меня завтра».\n\nГолосовые тоже можно: распознаю на этом компьютере и сохраню во «Входящие»; начните со слова «вопрос» — отвечу. Под ответом есть кнопка «Ответить голосом».\n\nКоманды:\n/inbox — что лежит во «Входящих»\n/brief — сводка на сегодня\n/chat on — все сообщения идут ассистенту (/chat off — снова во «Входящие»)\n/capture <текст> — во «Входящие» и в режиме чата\n/stop — остановить ответ\n/help — эта подсказка",
        "I'm Little Helper. Send me a thought or a to-do and I'll put it in the Inbox.\n\nTo ask the assistant, start a message with «?», e.g. «? what do I have tomorrow».\n\nVoice messages work too: I recognize them on this computer and put them in the Inbox; start with «question» and I'll answer. Answers have a «Reply by voice» button.\n\nCommands:\n/inbox — what is in the Inbox\n/brief — today's brief\n/chat on — every message goes to the assistant (/chat off — back to the Inbox)\n/capture <text> — to the Inbox, also in chat mode\n/stop — stop the answer\n/help — this help",
    ),
    // ---- Telegram chat with the assistant (add-telegram-chat)
    (
        "telegram.chat_on",
        "Режим чата включён: сообщения идут ассистенту. Во «Входящие» — /capture <текст>. Выключить: /chat off",
        "Chat mode is on: messages go to the assistant. To the Inbox: /capture <text>. Turn it off: /chat off",
    ),
    (
        "telegram.chat_off",
        "Режим чата выключен: сообщения снова идут во «Входящие». Спросить ассистента — «?» в начале сообщения.",
        "Chat mode is off: messages go to the Inbox again. To ask the assistant, start a message with «?».",
    ),
    (
        "telegram.chat_usage",
        "/chat on — сообщения идут ассистенту, /chat off — во «Входящие».",
        "/chat on — messages go to the assistant, /chat off — to the Inbox.",
    ),
    (
        "telegram.capture_usage",
        "Напишите текст после команды: /capture купить хлеб",
        "Put the text after the command: /capture buy bread",
    ),
    (
        "telegram.ask_empty",
        "Напишите вопрос после «?», например «? что у меня завтра».",
        "Put the question after «?», e.g. «? what do I have tomorrow».",
    ),
    (
        "telegram.chat_thread_title",
        "Чат в Телеграме, {date}",
        "Telegram, {date}",
    ),
    (
        "telegram.chat_no_model",
        "Ассистенту не задана модель: войдите через ChatGPT или выберите модель в приложении (Настройки).",
        "The assistant has no model: sign in with ChatGPT or pick a model in the app (Settings).",
    ),
    (
        "telegram.chat_stopped",
        "Ответ остановлен.",
        "The answer was stopped.",
    ),
    (
        "telegram.chat_error",
        "Не получилось ответить: что-то пошло не так внутри помощника. Повторите; если повторяется — откройте приложение.",
        "Could not answer: something went wrong inside the assistant. Try again; if it keeps happening, open the app.",
    ),
    (
        "telegram.diagram_note",
        "📊 Диаграмма — в приложении",
        "📊 Diagram — open the app",
    ),
    (
        "telegram.chat_empty",
        "Ассистент ничего не ответил.",
        "The assistant gave no answer.",
    ),
    (
        "telegram.stop_done",
        "Останавливаю ответ.",
        "Stopping the answer.",
    ),
    (
        "telegram.stop_none",
        "Сейчас ничего не пишется.",
        "Nothing is being written now.",
    ),
    (
        "telegram.approval",
        "Разрешить «{tool}»?\n{details}",
        "Allow «{tool}»?\n{details}",
    ),
    ("telegram.approve_allow", "Разрешить", "Allow"),
    ("telegram.approve_deny", "Отклонить", "Deny"),
    (
        "telegram.approve_thread",
        "Разрешать сегодня",
        "Allow today",
    ),
    ("telegram.approved_allow", "✓ Разрешено", "✓ Allowed"),
    ("telegram.approved_deny", "✗ Отклонено", "✗ Denied"),
    (
        "telegram.approved_thread",
        "✓ Разрешено на сегодня",
        "✓ Allowed for today",
    ),
    (
        "telegram.approval_gone",
        "Запрос уже неактуален",
        "This request is no longer pending",
    ),
    (
        "telegram.paired",
        "Готово: этот чат связан с Little Helper.",
        "Done: this chat is now linked to Little Helper.",
    ),
    (
        "telegram.wrong_code",
        "Код не подошёл или устарел. Получите новый: lh telegram pair",
        "The code is wrong or expired. Get a new one: lh telegram pair",
    ),
    (
        "telegram.text_only",
        "Пока я принимаю текст и голосовые сообщения.",
        "For now I accept text and voice messages.",
    ),
    // ---- Telegram voice (change add-telegram-voice)
    ("telegram.voice_mark", " (голос)", " (voice)"),
    (
        "telegram.voice_reply",
        "🔊 Ответить голосом",
        "🔊 Reply by voice",
    ),
    (
        "telegram.voice_preparing",
        "Записываю голосовое…",
        "Recording a voice message…",
    ),
    (
        "telegram.voice_gone",
        "Этот текст уже не озвучить — попросите ещё раз.",
        "This text can no longer be read aloud — ask again.",
    ),
    (
        "telegram.voice_reply_failed",
        "Голосом не получилось ({reason}). Ответ — текстом выше.",
        "Could not reply by voice ({reason}). The answer is in the text above.",
    ),
    (
        "telegram.voice_unavailable",
        "Голосовые пока не распознать: служба ещё запускается. Повторите через минуту.",
        "Cannot recognize voice messages yet: the service is still starting. Try again in a minute.",
    ),
    (
        "telegram.voice_too_long",
        "Голосовое слишком длинное: распознаю до {seconds} с. Разбейте на части.",
        "The voice message is too long: I recognize up to {seconds} s. Split it into parts.",
    ),
    (
        "telegram.voice_download_failed",
        "Не получилось скачать голосовое из Телеграма. Отправьте ещё раз.",
        "Could not download the voice message from Telegram. Send it again.",
    ),
    (
        "telegram.voice_model_missing",
        "Чтобы понимать голосовые, скачайте модель распознавания: приложение → Настройки → Голос (или `lh listen --download`). Распознавание идёт на этом компьютере.",
        "To understand voice messages, download the speech model: app → Settings → Voice (or `lh listen --download`). Recognition runs on this computer.",
    ),
    (
        "telegram.voice_no_engine",
        "Голосовое не распознать: {reason}",
        "Cannot recognize the voice message: {reason}",
    ),
    (
        "telegram.voice_bad_audio",
        "Не разобрал запись: файл повреждён или в неизвестном формате.",
        "Could not read the recording: the file is damaged or in an unknown format.",
    ),
    (
        "telegram.voice_failed",
        "Не получилось распознать голосовое. Повторите; если повторяется — откройте приложение.",
        "Could not recognize the voice message. Try again; if it keeps happening, open the app.",
    ),
    (
        "telegram.voice_empty",
        "Не расслышал слов — запишите ещё раз, пожалуйста.",
        "I heard no words — please record it again.",
    ),
    ("telegram.due", " (срок: {date})", " (due: {date})"),
    (
        "telegram.due_later",
        " (срок уточню при разборе)",
        " (I'll clarify the date when processing)",
    ),
    (
        "telegram.captured",
        "Во «Входящих»: {text}{due}",
        "In the Inbox: {text}{due}",
    ),
    (
        "telegram.captured_note",
        "Сохранено как заметка: {text}\nМодуль «Продуктивность и цели» выключен — включите его в приложении (Настройки → Модули), чтобы разбирать входящие.",
        "Saved as a note: {text}\nThe «Productivity and goals» module is off — turn it on in the app (Settings → Modules) to process the Inbox.",
    ),
    (
        "telegram.inbox_empty",
        "Во «Входящих» пусто.",
        "The Inbox is empty.",
    ),
    (
        "telegram.inbox_head",
        "Во «Входящих» {n}:",
        "In the Inbox: {n}",
    ),
    ("telegram.more", "…и ещё {n}", "…and {n} more"),
    (
        "telegram.inbox_failed",
        "Не получилось прочитать «Входящие».",
        "Could not read the Inbox.",
    ),
    (
        "telegram.too_long",
        "Не сохранилось: текст длиннее {limit} символов.",
        "Not saved: the text is longer than {limit} characters.",
    ),
    (
        "telegram.not_saved",
        "Не сохранилось: что-то пошло не так внутри помощника. Повторите; если повторяется — откройте приложение.",
        "Not saved: something went wrong inside the assistant. Try again; if it keeps happening, open the app.",
    ),
    (
        "telegram.brief_unavailable",
        "Сводка недоступна.",
        "The brief is unavailable.",
    ),
    (
        "telegram.brief_module_off",
        "Сводка — часть модуля «Продуктивность и цели», он выключен. Включите его в приложении: Настройки → Модули.",
        "The brief is part of the «Productivity and goals» module, which is off. Turn it on in the app: Settings → Modules.",
    ),
    (
        "telegram.brief_failed",
        "Сводка не собралась. Повторите позже; если повторяется — откройте приложение.",
        "The brief could not be built. Try again later; if it keeps happening, open the app.",
    ),
    (
        "telegram.test_message",
        "Little Helper на связи. Это проверочное сообщение.",
        "Little Helper is here. This is a test message.",
    ),
    (
        "telegram.not_paired",
        "Telegram не привязан: выполните lh telegram pair",
        "Telegram is not paired: run lh telegram pair",
    ),
    (
        "telegram.no_token",
        "Токен Telegram-бота не задан: lh secret set telegram",
        "the Telegram bot token is not set: lh secret set telegram",
    ),
    (
        "telegram.off",
        "Telegram выключен (telegram.enabled: false); включить: lh settings set telegram.enabled true",
        "Telegram is off (telegram.enabled: false); turn it on: lh settings set telegram.enabled true",
    ),
    // ---- the plain morning brief (written by code)
    (
        "brief.head",
        "Сводка на {weekday}, {date}.",
        "Brief for {weekday}, {date}.",
    ),
    ("brief.until", "до {time}", "by {time}"),
    (
        "brief.all_day",
        "• весь день — {title}{place}",
        "• all day — {title}{place}",
    ),
    ("brief.calendar", "Календарь:", "Calendar:"),
    (
        "brief.calendar_off",
        "Календарь не подключён.",
        "The calendar is not connected.",
    ),
    (
        "brief.calendar_unread",
        "Календарь сейчас не удалось прочитать, сохранённых событий на этот день нет.",
        "The calendar could not be read now, and there are no saved events for this day.",
    ),
    ("brief.no_events", "Событий нет.", "No events."),
    (
        "brief.calendar_partial",
        "Часть календарей сейчас недоступна: показаны сохранённые события.",
        "Some calendars are unavailable now: saved events are shown.",
    ),
    ("brief.overdue", "Просрочено:", "Overdue:"),
    (
        "brief.overdue_line",
        "• {title} — срок был {when}",
        "• {title} — was due {when}",
    ),
    ("brief.due_today", "Срок сегодня:", "Due today:"),
    (
        "brief.waiting_people",
        "Ждём от людей:",
        "Waiting on people:",
    ),
    ("brief.waiting_person", "• {name} — {n}", "• {name} — {n}"),
    (
        "brief.waiting",
        "Пора напомнить (ожидаю):",
        "Time to follow up (waiting):",
    ),
    (
        "brief.follow_up",
        " — контроль {when}",
        " — follow up {when}",
    ),
    (
        "brief.suggested",
        "Что можно сделать:",
        "What you could do:",
    ),
    (
        "brief.stalled_projects",
        "Проекты без следующего действия:",
        "Projects without a next action:",
    ),
    (
        "brief.nothing_due",
        "Дел со сроком на сегодня нет.",
        "Nothing is due today.",
    ),
    (
        "brief.inbox",
        "Во «Входящих» ждут разбора: {n}.",
        "Waiting in the Inbox: {n}.",
    ),
    (
        "brief.quiet_day",
        "Сегодня тихий день: только эта сводка, без напоминаний.",
        "Today is a quiet day: only this brief, no reminders.",
    ),
    ("brief.goals", "Цели: {list}", "Goals: {list}"),
    (
        "brief.goal_behind_pct",
        "отстаёт: {pct}% при плане {plan}%",
        "behind: {pct}% against a plan of {plan}%",
    ),
    ("brief.goal_behind", "отстаёт", "behind"),
    (
        "brief.goal_stalled",
        "без движения {days} дн.",
        "no movement for {days} days",
    ),
    (
        "brief.goal_reflection",
        "пора рефлексии",
        "time for a reflection",
    ),
    // ---- weekly review (plain texts by code; the model only rephrases the intro)
    ("review.step.inbox", "Входящие", "Inbox"),
    (
        "review.step.actions",
        "Действия: просрочено и срок на неделе",
        "Actions: overdue and due this week",
    ),
    ("review.step.waiting", "Ожидаю", "Waiting for"),
    (
        "review.step.projects",
        "Проекты без следующего действия",
        "Projects without a next action",
    ),
    ("review.step.someday", "Когда-нибудь", "Someday"),
    (
        "review.step.calendar",
        "Календарь на неделю вперёд",
        "Calendar for the coming week",
    ),
    ("review.step.goals", "Цели", "Goals"),
    (
        "review.q.inbox",
        "Разберём «Входящие» до нуля?",
        "Shall we clear the Inbox to zero?",
    ),
    (
        "review.q.inbox_empty",
        "«Входящие» пусты.",
        "The Inbox is empty.",
    ),
    (
        "review.q.actions",
        "Что из этого сделано, что перенести, что снять?",
        "What is done, what moves, what goes?",
    ),
    (
        "review.q.waiting",
        "От кого пора получить ответ?",
        "Whom is it time to follow up with?",
    ),
    (
        "review.q.projects",
        "Какое следующее действие у каждого проекта?",
        "What is the next action of each project?",
    ),
    (
        "review.q.someday",
        "Что из этого пора начать, а что уже не нужно?",
        "What is it time to start, and what is no longer needed?",
    ),
    (
        "review.q.calendar",
        "Что на неделе требует подготовки?",
        "What in the coming week needs preparation?",
    ),
    (
        "review.q.goals",
        "Как идут цели и что следующее по каждой?",
        "How are the goals going and what is next for each?",
    ),
    (
        "review.q.nothing",
        "Здесь всё в порядке.",
        "Nothing to do here.",
    ),
    (
        "review.note.inbox",
        "Во «Входящих» {n}, самому старому {days} дн.",
        "{n} in the Inbox, the oldest is {days} days old",
    ),
    (
        "review.note.calendar_off",
        "Календарь не подключён.",
        "No calendar is connected.",
    ),
    (
        "review.note.calendar_unread",
        "Календарь сейчас не прочитать; показаны сохранённые события.",
        "The calendar cannot be read now; saved events are shown.",
    ),
    ("review.p.complete", "Сделано", "Done"),
    ("review.p.received", "Получено", "Received"),
    ("review.p.defer", "Перенести на {date}", "Move to {date}"),
    ("review.p.drop", "Снять", "Drop"),
    (
        "review.p.next_action",
        "Задать следующее действие",
        "Set the next action",
    ),
    (
        "review.p.activate",
        "Сделать следующим действием",
        "Make it a next action",
    ),
    (
        "review.p.project_someday",
        "Отложить в «Когда-нибудь»",
        "Move to Someday",
    ),
    (
        "review.d.overdue",
        "просрочено, срок {date}",
        "overdue, due {date}",
    ),
    ("review.d.due", "срок {date}", "due {date}"),
    ("review.d.follow_up", "контроль {date}", "follow up {date}"),
    ("review.d.waiting_on", "ждём: {who}", "waiting on {who}"),
    ("review.d.progress", "{pct}%", "{pct}%"),
    (
        "review.d.progress_plan",
        "{pct}% при плане {plan}%",
        "{pct}% against a plan of {plan}%",
    ),
    (
        "review.d.stalled",
        "без движения {days} дн.",
        "no movement for {days} days",
    ),
    (
        "review.d.reflection",
        "пора рефлексии",
        "time for a reflection",
    ),
    (
        "review.d.no_next",
        "нет следующего действия",
        "no next action",
    ),
    (
        "review.intro.head",
        "Итоги недели, {date}.",
        "Weekly review, {date}.",
    ),
    ("review.intro.inbox", "Во «Входящих»: {n}.", "Inbox: {n}."),
    (
        "review.intro.actions",
        "Просрочено: {overdue}, срок на неделе: {soon}.",
        "Overdue: {overdue}, due this week: {soon}.",
    ),
    (
        "review.intro.waiting",
        "Ожидаю: {n}, из них пора напомнить: {due}.",
        "Waiting for: {n}, due for a follow-up: {due}.",
    ),
    (
        "review.intro.projects",
        "Проектов без следующего действия: {n}.",
        "Projects without a next action: {n}.",
    ),
    (
        "review.intro.someday",
        "В «Когда-нибудь»: {n}.",
        "Someday: {n}.",
    ),
    (
        "review.intro.calendar",
        "Событий на неделе: {n}.",
        "Events in the coming week: {n}.",
    ),
    (
        "review.intro.goals",
        "Активных целей: {n}, отстают: {behind}, без движения: {stalled}, пора рефлексии: {due}.",
        "Active goals: {n}, behind: {behind}, stalled: {stalled}, due for a reflection: {due}.",
    ),
    (
        "review.intro.questions",
        "Вопросы обзора:",
        "Review questions:",
    ),
    (
        "review.telegram",
        "Пора еженедельного обзора.\n{summary}\nОткройте Little Helper → «Обзор» или выполните lh review.",
        "Time for the weekly review.\n{summary}\nOpen Little Helper → «Review» or run lh review.",
    ),
    (
        "review.telegram.summary",
        "Входящие: {inbox} · просрочено: {overdue} · ожидаю: {waiting} · проекты без действия: {projects}",
        "Inbox: {inbox} · overdue: {overdue} · waiting: {waiting} · projects without an action: {projects}",
    ),
    // ---- lh review
    ("cli.review.proposal", "[{id}] {label}", "[{id}] {label}"),
    (
        "cli.review.hint",
        "Принять: lh review accept <номер> [--title …] [--date …]   Пропустить: lh review skip <номер>   Шаг пройден: lh review step <шаг>   Завершить: lh review finish",
        "Accept: lh review accept <number> [--title …] [--date …]   Skip: lh review skip <number>   Step gone through: lh review step <step>   Finish: lh review finish",
    ),
    (
        "cli.review.continued",
        "Продолжаю обзор, начатый {date}: списки в нём на тот день. Начать заново со свежими данными: lh review --fresh (начатый обзор закроется).",
        "Continuing the review started on {date}: its lists are as of that day. Start over with fresh data: lh review --fresh (the started review is closed).",
    ),
    (
        "cli.review.none",
        "Открытого обзора нет. Начать: lh review",
        "No open review. Start one: lh review",
    ),
    (
        "cli.review.accepted",
        "Принято: {label}",
        "Accepted: {label}",
    ),
    (
        "cli.review.skipped",
        "Пропущено: {label}",
        "Skipped: {label}",
    ),
    (
        "cli.review.finished",
        "Обзор завершён: принято {accepted}, пропущено {skipped}.",
        "Review finished: {accepted} accepted, {skipped} skipped.",
    ),
    (
        "cli.review.step_done",
        "Шаг «{step}» пройден.",
        "Step «{step}» gone through.",
    ),
    ("cli.review.done_mark", "(пройден)", "(gone through)"),
    // ---- reminders (texts by code; the model only rephrases goal reminders)
    (
        "reminder.message",
        "Напоминание: {text}",
        "Reminder: {text}",
    ),
    (
        "reminder.message_late",
        "Напоминание (было на {when}): {text}",
        "Reminder (was due {when}): {text}",
    ),
    ("reminder.action_at", "Пора: {title}", "Time for: {title}"),
    (
        "reminder.action_before",
        "Через {n} мин: {title}",
        "In {n} min: {title}",
    ),
    (
        "reminder.waiting",
        "Пора напомнить ({who}): {title}",
        "Time to follow up ({who}): {title}",
    ),
    (
        "reminder.waiting_nobody",
        "Пора проверить: {title}",
        "Time to check: {title}",
    ),
    (
        "reminder.goal",
        "По цели «{goal}» {days} дн. без отметок. Следующее действие — {next}. Оставить, перенести или пересмотреть?",
        "Goal «{goal}»: no movement for {days} days. Next action: {next}. Keep, move or revise?",
    ),
    (
        "reminder.goal_no_next",
        "По цели «{goal}» {days} дн. без отметок, следующего действия нет. Оставить, перенести или пересмотреть?",
        "Goal «{goal}»: no movement for {days} days and no next action. Keep, move or revise?",
    ),
    ("brief.reminders", "Напоминания:", "Reminders:"),
    (
        "approval.reminder_add",
        "Напомнить: {text}",
        "Remind: {text}",
    ),
    ("approval.reminder_when", "Когда: {when}", "When: {when}"),
    (
        "approval.reminder_quiet",
        "(это в тихие часы; напоминание всё равно придёт)",
        "(inside the quiet hours; it will still come)",
    ),
    // ---- lh remind / lh reminders
    (
        "cli.remind.added",
        "Напомню {when}: {text}",
        "Will remind {when}: {text}",
    ),
    ("cli.reminders.none", "Напоминаний нет.", "No reminders."),
    (
        "cli.reminders.cancelled",
        "Напоминание отменено: {id}",
        "Reminder cancelled: {id}",
    ),
    // ---- lh say (change add-tts)
    (
        "cli.say.reading",
        "Озвучиваю ({n} абз.). Ctrl-C — остановить.",
        "Reading aloud ({n} paragraph(s)). Ctrl-C stops.",
    ),
    (
        "cli.say.started",
        "Озвучиваю ({n} абз.). Остановить: lh say --stop",
        "Reading aloud ({n} paragraph(s)). Stop: lh say --stop",
    ),
    ("cli.say.stopped", "Остановлено.", "Stopped."),
    (
        "cli.say.replaced",
        "Прервано: начато другое озвучивание или новое сообщение.",
        "Interrupted by another reading or a new message.",
    ),
    (
        "cli.say.no_voices",
        "Голосов нет: {why}",
        "No voices: {why}",
    ),
    (
        "cli.say.need_text",
        "Что озвучить? lh say \"текст\" (или - для stdin)",
        "What to read? lh say \"text\" (or - for stdin)",
    ),
    // ---- module registry
    (
        "module.productivity.title",
        "Продуктивность и цели",
        "Productivity and goals",
    ),
    (
        "module.productivity.description",
        "сбор во «Входящие», разбор, следующие действия, проекты, цели, утренняя сводка и обзоры",
        "inbox capture, clarifying, next actions, projects, goals, the morning brief and reviews",
    ),
    (
        "module.productivity.enable_phrase",
        "включи модуль продуктивности",
        "turn on the productivity module",
    ),
    ("module.productivity.part.goals", "Цели", "Goals"),
    (
        "module.productivity.part.weekly_review",
        "Итоги недели",
        "Weekly review",
    ),
    ("module.productivity.screen.today", "Сегодня", "Today"),
    ("module.productivity.screen.inbox", "Входящие", "Inbox"),
    ("module.productivity.screen.actions", "Дела", "Actions"),
    ("module.productivity.screen.goals", "Цели", "Goals"),
    (
        "module.productivity.job.morning_brief",
        "Утренняя сводка",
        "Morning brief",
    ),
    (
        "module.productivity.job.weekly_review",
        "Итоги недели",
        "Weekly review",
    ),
    (
        "module.productivity.job.goal_nudges",
        "Напоминания о целях",
        "Goal reminders",
    ),
    (
        "module.head",
        "{module}: {description}",
        "{module}: {description}",
    ),
    (
        "module.part_head",
        "{module} — часть «{part}»",
        "{module} — part «{part}»",
    ),
    (
        "module.items",
        "Экраны: {screens}. Задачи по расписанию: {jobs}. Инструменты ассистента: {tools}. При выключении все данные сохраняются.",
        "Screens: {screens}. Scheduled jobs: {jobs}. Tools for the assistant: {tools}. Turning it off keeps all its data.",
    ),
    ("module.items_none", "пока нет", "none yet"),
    // ---- lh: actions, projects, waiting, someday, done
    ("cli.tasks.due", "срок {date}", "due {date}"),
    ("cli.tasks.from", "с {date}", "from {date}"),
    (
        "cli.tasks.nothing_fits",
        "Под эти условия ничего не подходит.",
        "Nothing fits these filters.",
    ),
    (
        "cli.tasks.project",
        "проект «{project}»",
        "project «{project}»",
    ),
    (
        "cli.tasks.shown",
        "(показано {shown} из {total}; больше — с --limit)",
        "({shown} of {total} shown; --limit for more)",
    ),
    (
        "cli.tasks.stalled",
        "! у проекта «{project}» нет следующего действия",
        "! project «{project}» has no next action",
    ),
    (
        "cli.tasks.no_actions",
        "Следующих действий нет.",
        "No next actions.",
    ),
    ("cli.tasks.no_context", "(без контекста)", "(no context)"),
    ("cli.tasks.no_projects", "Проектов нет.", "No projects."),
    ("cli.tasks.next_count", "следующих: {n}", "{n} next"),
    ("cli.tasks.waiting_count", ", ждём: {n}", ", {n} waiting"),
    (
        "cli.tasks.no_next_flag",
        "  ! нет следующего действия",
        "  ! no next action",
    ),
    (
        "cli.tasks.no_waiting",
        "Ждать нечего.",
        "Nothing to wait for.",
    ),
    (
        "cli.tasks.follow_up",
        "  напомнить {date}",
        "  follow up {date}",
    ),
    ("cli.tasks.overdue_flag", "  ! просрочено", "  ! overdue"),
    (
        "cli.tasks.someday_empty",
        "Список «Когда-нибудь» пуст.",
        "The someday list is empty.",
    ),
    ("cli.tasks.done", "Готово: {title}", "Done: {title}"),
    (
        "cli.tasks.done_stalled",
        "У проекта «{project}» теперь нет следующего действия: добавьте его (lh capture или в чате).",
        "Project «{project}» has no next action now: add one (lh capture, or ask in chat).",
    ),
    // ---- lh capture, lh inbox
    (
        "cli.listen.downloading",
        "Скачиваю модель распознавания «{model}»: {pct}% ({done} из {total} МБ)",
        "Downloading the speech model \"{model}\": {pct}% ({done} of {total} MB)",
    ),
    (
        "cli.listen.downloaded",
        "Модель «{model}» готова: {dir}",
        "Model \"{model}\" is ready: {dir}",
    ),
    (
        "cli.listen.empty",
        "Речь не распознана: в записи тишина или шум.",
        "No speech recognized: the recording is silence or noise.",
    ),
    (
        "cli.listen.meta",
        "язык: {lang}, запись {secs} с, распознано за {ms} мс",
        "language: {lang}, {secs} s of audio, recognized in {ms} ms",
    ),
    (
        "cli.capture.done",
        "Сохранено во «Входящие»: {id}",
        "Captured to Inbox: {id}",
    ),
    (
        "cli.capture.suggested",
        "предполагаемый срок: {due}",
        "suggested date: {due}",
    ),
    (
        "cli.capture.attached",
        "вложение: {name} ({size} байт)",
        "attached: {name} ({size} bytes)",
    ),
    (
        "cli.capture.module_off",
        "Модуль «Продуктивность и цели» выключен: запись сохранена как заметка. Чтобы разбирать «Входящие», включите его: lh module enable productivity",
        "The productivity module is off: the item is kept as a note. Turn it on to clarify Inbox items: lh module enable productivity",
    ),
    ("cli.inbox.empty", "Во «Входящих» пусто.", "Inbox is empty."),
    ("cli.inbox.files", "  +файлов: {n}", "  +{n} file(s)"),
    ("cli.inbox.status", "статус", "status"),
    ("cli.inbox.source", "источник", "source"),
    ("cli.inbox.captured", "сохранено", "captured"),
    (
        "cli.inbox.uncovered",
        "уточнить время: «{phrase}»",
        "time phrase to clarify: \"{phrase}\"",
    ),
    ("cli.inbox.deleted", "Удалено: {id}", "Deleted {id}"),
    // ---- lh settings, lh module
    (
        "cli.settings.restart",
        "Чтобы применить, перезапустите демон: {keys} (lh service restart)",
        "Restart the daemon to apply: {keys} (lh service restart)",
    ),
    ("cli.module.on", "вкл", "on"),
    ("cli.module.off", "выкл", "off"),
    ("cli.module.parts", "части:  ", "parts:  "),
    ("cli.module.screens", "экраны: ", "screens:"),
    ("cli.module.jobs", "задачи: ", "jobs:   "),
    ("cli.module.tools", "инструм.:", "tools:  "),
    ("cli.module.inactive", "{id} (неактивно)", "{id} (inactive)"),
    (
        "cli.module.turned_on",
        "Включено: {title} — {description}",
        "Turned on: {title} — {description}",
    ),
    (
        "cli.module.turned_off",
        "Выключено: {title} (данные сохранены)",
        "Turned off: {title} (its data is kept)",
    ),
    (
        "cli.module.part_on",
        "Включена часть `{part}` модуля «{title}»",
        "Turned on part `{part}` of {title}",
    ),
    (
        "cli.module.part_off",
        "Выключена часть `{part}` модуля «{title}» (данные сохранены)",
        "Turned off part `{part}` of {title} (its data is kept)",
    ),
    // ---- lh brief
    (
        "cli.brief.plain",
        "(текст без модели: {why})",
        "(plain text: {why})",
    ),
    (
        "cli.brief.not_delivered",
        "{channel}: не доставлено — {error}",
        "{channel}: not delivered — {error}",
    ),
    (
        "cli.brief.unknown_error",
        "неизвестная ошибка",
        "unknown error",
    ),
    ("cli.brief.today", "сегодня", "today"),
    (
        "cli.brief.none",
        "Сводки на {day} пока нет. Собрать сейчас: lh brief --now{flag}",
        "No brief for {day} yet. Build one now: lh brief --now{flag}",
    ),
    // ---- lh telegram
    ("cli.telegram.on", "включён", "on"),
    (
        "cli.telegram.off",
        "выключен (включает lh telegram pair)",
        "off (lh telegram pair turns it on)",
    ),
    ("cli.telegram.bot", "Бот", "Bot"),
    ("cli.telegram.unknown", "неизвестен", "unknown"),
    ("cli.telegram.owner", "Владелец", "Owner"),
    (
        "cli.telegram.owner_line",
        "{name} (чат {chat}, привязан {at})",
        "{name} (chat {chat}, paired {at})",
    ),
    (
        "cli.telegram.not_paired_pending",
        "не привязан (код ждёт /start <код>)",
        "not paired (a pairing code is waiting for /start <code>)",
    ),
    (
        "cli.telegram.not_paired",
        "не привязан (lh telegram pair)",
        "not paired (lh telegram pair)",
    ),
    ("cli.telegram.polling", "Опрос", "Polling"),
    ("cli.telegram.running", "работает", "running"),
    (
        "cli.telegram.stopped_off",
        "остановлен (Telegram выключен)",
        "stopped (Telegram is off)",
    ),
    (
        "cli.telegram.stopped_token",
        "остановлен (нет токена бота: lh secret set telegram)",
        "stopped (no bot token: lh secret set telegram)",
    ),
    ("cli.telegram.starting", "запускается", "starting"),
    ("cli.telegram.last_error", "Последняя ошибка", "Last error"),
    (
        "cli.telegram.open_link",
        "Откройте https://t.me/{bot}?start={code} и нажмите «Start»,",
        "Open https://t.me/{bot}?start={code} and press Start,",
    ),
    (
        "cli.telegram.or_send",
        "или отправьте @{bot}: /start {code}",
        "or send this to @{bot}: /start {code}",
    ),
    (
        "cli.telegram.send",
        "Отправьте своему боту: /start {code}",
        "Send this to your bot: /start {code}",
    ),
    (
        "cli.telegram.code_once",
        "Код одноразовый и действует 10 минут.",
        "The code works once, for 10 minutes.",
    ),
    (
        "cli.telegram.waiting",
        "Жду сообщение… (Ctrl-C — прервать)",
        "Waiting for the message… (Ctrl-C to stop)",
    ),
    (
        "cli.telegram.paired",
        "Привязан чат {name} (чат {chat}).",
        "Paired with {name} (chat {chat}).",
    ),
    (
        "cli.telegram.code_void",
        "код больше не действует; запустите lh telegram pair ещё раз",
        "the code is no longer valid; run lh telegram pair again",
    ),
    (
        "cli.telegram.timeout",
        "за 10 минут /start <код> не пришёл; запустите lh telegram pair ещё раз",
        "no /start <code> within 10 minutes; run lh telegram pair again",
    ),
    (
        "cli.telegram.unpaired",
        "Отвязано: бот игнорирует все чаты, пока вы не привяжете новый.",
        "Unpaired: the bot ignores every chat until you pair again.",
    ),
    (
        "cli.telegram.nothing_to_unpair",
        "Отвязывать нечего: чат не привязан.",
        "Nothing to unpair: no chat is paired.",
    ),
    (
        "cli.telegram.test_sent",
        "Проверочное сообщение отправлено в чат {chat}.",
        "Test message sent to chat {chat}.",
    ),
    // ---- lh goals
    (
        "cli.goals.none",
        "Целей пока нет. Добавить: lh goals add \"…\" --framework smart --target «к маю»",
        "No goals yet. Add one: lh goals add \"…\" --framework smart --target «by May»",
    ),
    ("cli.goals.added", "Цель добавлена: {id}", "Added goal {id}"),
    (
        "cli.goals.bad_value",
        "`{value}` — не число и не done/undone",
        "`{value}` is not a number, done or undone",
    ),
    (
        "cli.goals.accept_hint",
        "Принять: lh goals accept {id}   Отклонить: lh goals reject {id}",
        "Accept: lh goals accept {id}   Reject: lh goals reject {id}",
    ),
    ("cli.goals.accepted", "Принято.", "Accepted."),
    ("cli.goals.rejected", "Отклонено.", "Rejected."),
    ("cli.goals.questions", "Вопросы:", "Questions:"),
    (
        "cli.goals.answer_hint",
        "Ответить: lh goals reflect {id} -a \"…\" -a \"…\"",
        "Answer with: lh goals reflect {id} -a \"…\" -a \"…\"",
    ),
    (
        "cli.goals.reflection_saved",
        "Рефлексия сохранена ({date}). {summary}",
        "Reflection saved ({date}). {summary}",
    ),
    (
        "cli.goals.next_reflection",
        "Следующая рефлексия: {date}",
        "Next reflection: {date}",
    ),
    (
        "cli.goals.deleted",
        "Цель удалена: {id}",
        "Deleted goal {id}",
    ),
];
