use tauri::AppHandle;

#[tauri::command]
pub async fn get_dependency_status(
    app: AppHandle,
) -> Result<bool, String> {
    Ok(crate::dependencies::get_installed_tools(&app).is_ok())
}

#[tauri::command]
pub async fn install_dependencies(
    app: AppHandle,
) -> Result<(), String> {
    crate::dependencies::ensure_dependencies(&app)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_dependencies(
    app: AppHandle,
) -> Result<(), String> {
    crate::dependencies::update_dependencies(&app)
        .await
        .map_err(|e| e.to_string())
}