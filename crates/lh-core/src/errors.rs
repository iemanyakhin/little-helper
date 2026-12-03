//! Human error texts (change humane-error-texts).
//!
//! Every error code the daemon, the model client or the app can produce maps to what happened,
//! in words a non-technical person understands, and what to do next. The app shows `title`
//! and `hint` (with a button where it has one), the CLI shows `title` and `cli` (which may name
//! a command), Telegram shows `title` and `hint`. The raw `[code] message` stays available as
//! details (Extended mode in the app, a «Подробности» line in the CLI, the log in Telegram).
//! Codes are machine-readable and never change; unknown codes get the [`UNKNOWN`] entry.

use crate::i18n::Lang;

/// Texts for one error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HumanError {
    pub code: &'static str,
    pub title_ru: &'static str,
    pub title_en: &'static str,
    /// Next step in the app and Telegram (no commands, no file paths).
    pub hint_ru: &'static str,
    pub hint_en: &'static str,
    /// Next step in the terminal (may name an `lh` command).
    pub cli_ru: &'static str,
    pub cli_en: &'static str,
}

/// The texts of one error in one language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Human {
    /// The canonical code ([`canonical`]).
    pub code: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
    pub cli: &'static str,
}

#[allow(clippy::too_many_arguments)]
const fn e(
    code: &'static str,
    title_ru: &'static str,
    title_en: &'static str,
    hint_ru: &'static str,
    hint_en: &'static str,
    cli_ru: &'static str,
    cli_en: &'static str,
) -> HumanError {
    HumanError {
        code,
        title_ru,
        title_en,
        hint_ru,
        hint_en,
        cli_ru,
        cli_en,
    }
}

/// Code of the entry used for codes the catalog does not know.
pub const UNKNOWN: &str = "internal";

/// Other spellings of the same situation → canonical code.
pub const ALIASES: &[(&str, &str)] = &[
    ("auth_failed", "auth"),
    ("budget", "billing"),
    ("chatgpt_unavailable", "unsupported"),
    ("degenerate_output", "invalid_output"),
    ("failed", "internal"),
    ("forbidden", "permission_denied"),
    ("invalid_account", "invalid_request"),
    ("keychain_timeout", "secret_store_timeout"),
    ("lhd_not_found", "install_failed"),
    ("model_error", "server"),
    ("rate_limited", "rate_limit"),
    ("relate", "internal"),
    ("sqlite", "internal"),
    ("start_timeout", "not_running"),
    ("timeout", "network"),
    ("unavailable", "server"),
];

/// Every canonical code, sorted by code (checked by a test).
pub const ERRORS: &[HumanError] = &[
    e(
        "already_connected",
        "Это уже подключено.",
        "This is already connected.",
        "Ничего делать не нужно.",
        "Nothing to do.",
        "Ничего делать не нужно.",
        "Nothing to do.",
    ),
    e(
        "already_undone",
        "Это уже отменено.",
        "This has already been undone.",
        "Ничего делать не нужно.",
        "Nothing to do.",
        "Ничего делать не нужно.",
        "Nothing to do.",
    ),
    e(
        "ambiguous",
        "Под это подходит несколько вариантов.",
        "Several matches fit this.",
        "Уточните — например, добавьте фамилию.",
        "Be more specific, for example add a last name.",
        "Уточните имя или укажите id из списка вариантов.",
        "Give a fuller name or an id from the list of candidates.",
    ),
    e(
        "auth",
        "Модель не пустила: ключ не подошёл или вход устарел.",
        "The model refused access: the key is wrong or the sign-in expired.",
        "Войдите заново или замените ключ в Настройках.",
        "Sign in again or replace the key in Settings.",
        "Войдите заново: lh login chatgpt, или замените ключ: lh secret set <провайдер>.",
        "Sign in again: lh login chatgpt, or replace the key: lh secret set <provider>.",
    ),
    e(
        "backup_failed",
        "Резервная копия не сохранилась.",
        "The backup was not saved.",
        "Проверьте подключение к GitHub в Настройках → Резервная копия.",
        "Check the GitHub connection in Settings → Backup.",
        "Проверьте: lh backup status.",
        "Check: lh backup status.",
    ),
    e(
        "bad_audio",
        "Запись не получилось прочитать.",
        "The recording could not be read.",
        "Запишите ещё раз; запись должна быть не длиннее пяти минут.",
        "Record again; a recording must be at most five minutes long.",
        "Проверьте файл: WAV, WebM, Ogg или M4A, не длиннее voice_input.max_seconds.",
        "Check the file: WAV, WebM, Ogg or M4A, no longer than voice_input.max_seconds.",
    ),
    e(
        "billing",
        "У модели закончился лимит или деньги на счёте.",
        "The model's limit or account balance has run out.",
        "Пополните счёт у провайдера или выберите другую модель.",
        "Top up the provider account or choose another model.",
        "Пополните счёт у провайдера или выберите другую модель: lh models.",
        "Top up the provider account or choose another model: lh models.",
    ),
    e(
        "codex_unavailable",
        "Codex не найден или не запущен.",
        "Codex is not installed or not running.",
        "Установите Codex и войдите в него, затем повторите.",
        "Install Codex and sign in to it, then try again.",
        "Установите Codex CLI и войдите: codex login.",
        "Install the Codex CLI and sign in: codex login.",
    ),
    e(
        "conflict",
        "Это уже изменилось или существует.",
        "This has already changed or exists.",
        "Обновите экран и повторите.",
        "Refresh the screen and try again.",
        "Посмотрите текущее состояние и повторите.",
        "Check the current state and try again.",
    ),
    e(
        "context_length",
        "Разговор стал слишком длинным для этой модели.",
        "The conversation is too long for this model.",
        "Начните новый разговор или выберите модель с большим контекстом.",
        "Start a new conversation or choose a model with a larger context.",
        "Начните новый разговор (lh chat без --thread) или выберите другую модель.",
        "Start a new conversation (lh chat without --thread) or choose another model.",
    ),
    e(
        "install_failed",
        "Не получилось установить службу помощника.",
        "The assistant service could not be installed.",
        "Переустановите приложение; если не помогло — откройте подробности.",
        "Reinstall the app; if that does not help, open the details.",
        "Установите службу заново: lh service install.",
        "Install the service again: lh service install.",
    ),
    e(
        "internal",
        "Что-то пошло не так внутри помощника.",
        "Something went wrong inside the assistant.",
        "Повторите. Если повторяется — откройте подробности и отправьте их разработчику.",
        "Try again. If it keeps happening, open the details and send them to the developer.",
        "Повторите; журнал службы: lh service logs.",
        "Try again; service log: lh service logs.",
    ),
    e(
        "interrupted",
        "Ответ прервался: помощник перезапускался.",
        "The answer was cut off: the assistant restarted.",
        "Повторите вопрос.",
        "Ask again.",
        "Повторите вопрос.",
        "Ask again.",
    ),
    e(
        "invalid_output",
        "Модель ответила не так, как нужно, — ответ прерван.",
        "The model answered in a broken way; the answer was cut off.",
        "Повторите вопрос или выберите другую модель.",
        "Ask again or choose another model.",
        "Повторите вопрос или выберите другую модель: -m <модель>.",
        "Ask again or choose another model: -m <model>.",
    ),
    e(
        "invalid_request",
        "В запросе чего-то не хватает или значение не подходит.",
        "Something is missing in the request or a value does not fit.",
        "Проверьте, что введено, и повторите.",
        "Check what you entered and try again.",
        "Проверьте аргументы команды (--help).",
        "Check the command's arguments (--help).",
    ),
    e(
        "limit",
        "Ответ прерван: в одном ответе слишком много шагов.",
        "The answer was cut off: too many steps in one answer.",
        "Разбейте задачу на части или напишите «продолжай».",
        "Split the task into parts or write «continue».",
        "Разбейте задачу на части; лимиты — agent.* в settings.yaml.",
        "Split the task into parts; limits are agent.* in settings.yaml.",
    ),
    e(
        "mcp_unavailable",
        "Подключение (MCP-сервер) не отвечает.",
        "The connection (MCP server) does not respond.",
        "Проверьте его в «Расширениях».",
        "Check it under Extensions.",
        "Проверьте: lh mcp list.",
        "Check: lh mcp list.",
    ),
    e(
        "module_disabled",
        "Эта часть помощника выключена.",
        "This part of the assistant is turned off.",
        "Включите её в Настройках → Модули.",
        "Turn it on in Settings → Modules.",
        "Включите модуль: lh module enable <модуль> (список: lh module list).",
        "Turn the module on: lh module enable <module> (list: lh module list).",
    ),
    e(
        "network",
        "Нет связи с сервисом модели.",
        "Cannot reach the model service.",
        "Проверьте интернет и повторите через минуту.",
        "Check the internet connection and try again in a minute.",
        "Проверьте интернет и повторите через минуту.",
        "Check the internet connection and try again in a minute.",
    ),
    e(
        "no_model",
        "Некому отвечать: нет ни входа, ни ключа модели.",
        "No one can answer: no model sign-in and no key.",
        "Войдите через ChatGPT или добавьте ключ в Настройках.",
        "Sign in with ChatGPT or add a key in Settings.",
        "Войдите: lh login chatgpt, или добавьте ключ: lh secret set <провайдер>.",
        "Sign in: lh login chatgpt, or add a key: lh secret set <provider>.",
    ),
    e(
        "no_target",
        "Не указано, куда отправить.",
        "No destination was given.",
        "Привяжите Telegram в Настройках.",
        "Link Telegram in Settings.",
        "Привяжите Telegram: lh telegram pair.",
        "Link Telegram: lh telegram pair.",
    ),
    e(
        "no_voice",
        "На этом компьютере нет голоса для озвучивания.",
        "This computer has no voice to read aloud.",
        "На Linux установите espeak-ng или Piper. На Mac проверьте голоса в «Системные настройки → Универсальный доступ → Устный контент».",
        "On Linux install espeak-ng or Piper. On a Mac check the voices in System Settings → Accessibility → Spoken Content.",
        "Linux: sudo apt install espeak-ng (или Piper и speech.piper_model). macOS: say -v '?' покажет голоса.",
        "Linux: sudo apt install espeak-ng (or Piper and speech.piper_model). macOS: say -v '?' lists the voices.",
    ),
    e(
        "not_found",
        "Не нашёл: возможно, это удалили или переименовали.",
        "Not found: it may have been deleted or renamed.",
        "Обновите список и выберите заново.",
        "Refresh the list and pick again.",
        "Проверьте имя или id в списке.",
        "Check the name or id in the list.",
    ),
    e(
        "not_installed",
        "Служба помощника ещё не установлена.",
        "The assistant service is not installed yet.",
        "Установите её — это займёт меньше минуты.",
        "Install it: it takes less than a minute.",
        "Установите службу: lh service install.",
        "Install the service: lh service install.",
    ),
    e(
        "not_running",
        "Помощник не запущен.",
        "The assistant is not running.",
        "Запустите его — без него нет ответов, сводки и напоминаний.",
        "Start it: without it there are no answers, briefs or reminders.",
        "Запустите службу: lhd (или при входе: lh service install).",
        "Start the service: lhd (or at login: lh service install).",
    ),
    e(
        "nothing_to_say",
        "Нечего озвучить: в тексте только код, таблицы или ссылки.",
        "Nothing to read aloud: the text has only code, tables or links.",
        "Выберите ответ с обычным текстом.",
        "Pick an answer with plain text.",
        "Передайте обычный текст: lh say \"…\".",
        "Pass plain text: lh say \"…\".",
    ),
    e(
        "permission_denied",
        "Нет доступа к этому файлу или действию.",
        "No access to this file or action.",
        "Проверьте разрешённые папки в Настройках.",
        "Check the allowed folders in Settings.",
        "Проверьте tools.fs.roots: lh settings get tools.fs.roots.",
        "Check tools.fs.roots: lh settings get tools.fs.roots.",
    ),
    e(
        "rate_limit",
        "Слишком много запросов: сервис модели просит подождать.",
        "Too many requests: the model service asks to wait.",
        "Повторите через пару минут или выберите другую модель.",
        "Try again in a couple of minutes or choose another model.",
        "Повторите через пару минут или выберите другую модель: -m <модель>.",
        "Try again in a couple of minutes or choose another model: -m <model>.",
    ),
    e(
        "secret_store_timeout",
        "Связка ключей macOS не ответила вовремя.",
        "The macOS Keychain did not answer in time.",
        "Если появилось окно «lhd хочет использовать…» — нажмите «Разрешить всегда» и повторите.",
        "If a window «lhd wants to use…» appeared, click «Always Allow» and try again.",
        "Если появилось окно «lhd хочет использовать…» — нажмите «Разрешить всегда» и повторите.",
        "If a window «lhd wants to use…» appeared, click «Always Allow» and try again.",
    ),
    e(
        "server",
        "Сервис модели сейчас не работает.",
        "The model service is down right now.",
        "Повторите позже или выберите другую модель.",
        "Try again later or choose another model.",
        "Повторите позже или выберите другую модель: -m <модель>.",
        "Try again later or choose another model: -m <model>.",
    ),
    e(
        "service_outdated",
        "Служба помощника старее приложения — этой функции в ней ещё нет.",
        "The assistant service is older than the app; it lacks this feature.",
        "Обновите службу.",
        "Update the service.",
        "Обновите службу: lh service update.",
        "Update the service: lh service update.",
    ),
    e(
        "settings_write",
        "Не получилось сохранить настройки.",
        "The settings could not be saved.",
        "Проверьте, что файл настроек можно изменять, и повторите.",
        "Check that the settings file is writable and try again.",
        "Проверьте права на файл settings.yaml.",
        "Check the permissions of settings.yaml.",
    ),
    e(
        "stt_model_missing",
        "Модель распознавания речи ещё не скачана.",
        "The speech recognition model is not downloaded yet.",
        "Скачайте её — это один раз, около 500 МБ; распознавание идёт на этом Mac.",
        "Download it once (about 500 MB); recognition runs on this Mac.",
        "Скачайте модель: lh listen --download",
        "Download the model: lh listen --download",
    ),
    e(
        "stt_unavailable",
        "Распознавание речи сейчас недоступно.",
        "Speech recognition is not available right now.",
        "В проекте «только локально» голос распознаётся только на этом Mac — проверьте настройки маршрутизации.",
        "In a local-only project voice is recognized only on this Mac; check the routing settings.",
        "Проверьте класс stt в policy.yaml: lh route",
        "Check the stt class in policy.yaml: lh route",
    ),
    e(
        "undo_conflict",
        "Отменить не получилось: это уже изменили после.",
        "Could not undo: it was changed afterwards.",
        "Откройте это место и поправьте вручную.",
        "Open it and fix it by hand.",
        "Посмотрите текущее состояние и поправьте вручную.",
        "Check the current state and fix it by hand.",
    ),
    e(
        "undo_expired",
        "Отменить уже нельзя: прошло слишком много времени.",
        "Too late to undo.",
        "Поправьте вручную: откройте это место в приложении.",
        "Fix it by hand: open it in the app.",
        "Поправьте вручную.",
        "Fix it by hand.",
    ),
    e(
        "unsupported",
        "Это пока не поддерживается.",
        "This is not supported yet.",
        "Попробуйте сделать иначе.",
        "Try another way.",
        "Попробуйте сделать иначе.",
        "Try another way.",
    ),
    e(
        "update_failed",
        "Не получилось обновить службу помощника.",
        "The assistant service could not be updated.",
        "Попробуйте ещё раз; если не помогло — откройте подробности.",
        "Try again; if that does not help, open the details.",
        "Обновите службу: lh service update.",
        "Update the service: lh service update.",
    ),
];

/// The canonical code of `code` (aliases resolved; unknown codes stay as they are).
pub fn canonical(code: &str) -> &str {
    let code = code.trim();
    ALIASES
        .iter()
        .find(|(a, _)| *a == code)
        .map_or(code, |(_, c)| c)
}

/// The catalog entry of `code` (after aliases), or `None` for an unknown code.
pub fn get(code: &str) -> Option<&'static HumanError> {
    let c = canonical(code);
    ERRORS.iter().find(|e| e.code == c)
}

/// Texts of `code` in `lang`; unknown codes get the [`UNKNOWN`] entry.
pub fn human(lang: Lang, code: &str) -> Human {
    let e = get(code)
        .or_else(|| get(UNKNOWN))
        .expect("the catalog has the unknown entry");
    match lang {
        Lang::Ru => Human {
            code: e.code,
            title: e.title_ru,
            hint: e.hint_ru,
            cli: e.cli_ru,
        },
        Lang::En => Human {
            code: e.code,
            title: e.title_en,
            hint: e.hint_en,
            cli: e.cli_en,
        },
    }
}

/// The text for the app and Telegram: what happened and what to do, in one paragraph.
pub fn app_text(lang: Lang, code: &str) -> String {
    let h = human(lang, code);
    format!("{} {}", h.title, h.hint)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_sorted_unique_and_aliases_point_to_entries() {
        let codes: Vec<&str> = ERRORS.iter().map(|e| e.code).collect();
        let mut sorted = codes.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            codes, sorted,
            "ERRORS must be sorted by code without duplicates"
        );
        for (a, c) in ALIASES {
            assert!(codes.contains(c), "alias {a} → unknown {c}");
        }
        assert!(codes.contains(&UNKNOWN));
    }

    #[test]
    fn texts_have_no_raw_codes_and_app_hints_no_commands() {
        for e in ERRORS {
            for s in [
                e.title_ru, e.title_en, e.hint_ru, e.hint_en, e.cli_ru, e.cli_en,
            ] {
                assert!(!s.trim().is_empty(), "{}: empty text", e.code);
                assert!(!s.contains('['), "{}: raw code in «{s}»", e.code);
            }
            for s in [e.hint_ru, e.hint_en] {
                assert!(
                    !s.contains("lh "),
                    "{}: command in the app hint «{s}»",
                    e.code
                );
                assert!(
                    !s.contains(".yaml"),
                    "{}: file in the app hint «{s}»",
                    e.code
                );
            }
        }
    }

    #[test]
    fn known_aliased_and_unknown_codes() {
        let h = human(Lang::Ru, "rate_limited");
        assert_eq!(h.code, "rate_limit");
        assert!(h.title.starts_with("Слишком много запросов"));
        assert_eq!(
            human(Lang::Ru, "keychain_timeout").code,
            "secret_store_timeout"
        );
        assert_eq!(human(Lang::En, "no_model").code, "no_model");
        assert!(human(Lang::Ru, "no_model").cli.contains("lh login chatgpt"));
        let u = human(Lang::Ru, "something_new");
        assert_eq!(u.code, UNKNOWN);
        assert_eq!(
            app_text(Lang::Ru, "not_found"),
            "Не нашёл: возможно, это удалили или переименовали. Обновите список и выберите заново."
        );
    }
}
