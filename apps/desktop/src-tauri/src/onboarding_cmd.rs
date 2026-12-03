//! Tauri commands of the first-run wizard, the in-app service update and Settings → «Ключи и
//! Telegram» (changes add-onboarding-wizard, add-in-app-service-update,
//! add-settings-secrets-telegram). The logic is in [`crate::core::onboarding`].

use lh_proto::auth::ChatgptAuthStatus;
use lh_proto::calendar::ConnectedAccount;
use lh_proto::secrets::{SecretList, SecretWritten};
use tauri::State;
use tauri::ipc::Channel;

use crate::core::onboarding::{ServiceInfo, ServiceUpdated, TelegramLink};
use crate::core::{Core, Result};

/// Update the service; `on_step` receives `copy`, `restart`, `check` as each starts.
#[tauri::command]
pub async fn update_service(
    core: State<'_, Core>,
    on_step: Channel<String>,
) -> Result<ServiceUpdated> {
    core.update_service(|s| {
        let _ = on_step.send(s.to_string());
    })
    .await
}

#[tauri::command]
pub async fn service_info(core: State<'_, Core>) -> Result<ServiceInfo> {
    core.service_info().await
}

#[tauri::command]
pub async fn chatgpt_status(core: State<'_, Core>) -> Result<ChatgptAuthStatus> {
    core.chatgpt_status().await
}

#[tauri::command]
pub async fn chatgpt_login(core: State<'_, Core>) -> Result<ChatgptAuthStatus> {
    core.chatgpt_login().await
}

#[tauri::command]
pub async fn secrets_presence(core: State<'_, Core>, accounts: Vec<String>) -> Result<SecretList> {
    core.secrets_presence(accounts).await
}

#[tauri::command]
pub async fn secret_set(
    core: State<'_, Core>,
    account: String,
    value: String,
) -> Result<SecretWritten> {
    core.secret_set(&account, &value).await
}

#[tauri::command]
pub async fn secret_delete(core: State<'_, Core>, account: String) -> Result<SecretWritten> {
    core.secret_delete(&account).await
}

#[tauri::command]
pub async fn telegram_link(core: State<'_, Core>) -> Result<TelegramLink> {
    core.telegram_link().await
}

#[tauri::command]
pub async fn telegram_unpair(core: State<'_, Core>) -> Result<bool> {
    core.telegram_unpair().await
}

#[tauri::command]
pub async fn calendar_connect_eventkit(core: State<'_, Core>) -> Result<ConnectedAccount> {
    core.calendar_connect_eventkit().await
}
