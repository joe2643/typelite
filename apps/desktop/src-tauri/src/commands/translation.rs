use std::sync::Mutex;
use tauri::{Emitter, Manager};

use crate::{pipeline::PipelineHandle, storage};

/// Serialises target switches (chip clicks and shortcut presses), so quick repeated presses
/// save their targets in the same order as they switched the running recording.
static TARGET_SWITCH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// Only the latest target selection should be published if several switches race the disk.
static TARGET_REVISION: Mutex<u64> = Mutex::new(0);

fn reserve_target<T>(change: impl FnOnce() -> Result<T, String>) -> Result<(T, u64), String> {
    let mut revision = TARGET_REVISION.lock().unwrap_or_else(|e| e.into_inner());
    let result = change()?;
    *revision += 1;
    Ok((result, *revision))
}

fn current_revision() -> u64 {
    *TARGET_REVISION.lock().unwrap_or_else(|e| e.into_inner())
}

/// Plan `translation-language-presets`: the built-in translation instructions of every
/// supported language, by code, for the Settings sheet (prefill and "Reset to default").
#[tauri::command]
pub fn get_translation_language_defaults() -> std::collections::BTreeMap<String, String> {
    crate::llm::prompt::default_translation_instructions_by_code()
}

#[tauri::command]
pub async fn set_active_translation_target(
    app: tauri::AppHandle,
    code: String,
    pipeline: tauri::State<'_, PipelineHandle>,
    config_manager: tauri::State<'_, storage::ConfigManager>,
) -> Result<storage::TranslationConfig, String> {
    let _guard = TARGET_SWITCH_LOCK.lock().await;
    let code = storage::normalize_translation_code(&code)
        .ok_or_else(|| "translation_target_not_configured".to_string())?;
    let config = config_manager
        .load()
        .await
        .map_err(|error| error.to_string())?;
    if !config.translation.targets.contains(&code) {
        return Err("translation_target_not_configured".to_string());
    }

    let (previous_operation_target, revision) =
        reserve_target(|| pipeline.switch_active_translation_target(code.clone()))?;
    persist_active_target(
        &app,
        &pipeline,
        &config_manager,
        config,
        code,
        previous_operation_target,
        revision,
    )
    .await
}

/// Switches a running Translate recording to its next target language (1 -> 2 -> 3 -> 1),
/// saves it as the active target and tells the windows. The Switch language shortcut calls
/// this. With one language it changes nothing.
#[tauri::command]
pub async fn cycle_translation_target(
    app: tauri::AppHandle,
    pipeline: tauri::State<'_, PipelineHandle>,
    config_manager: tauri::State<'_, storage::ConfigManager>,
) -> Result<storage::TranslationConfig, String> {
    let (change, revision) = reserve_target(|| pipeline.cycle_active_translation_target())?;
    save_cycle(&app, &pipeline, &config_manager, change, revision).await
}

async fn save_cycle(
    app: &tauri::AppHandle,
    pipeline: &PipelineHandle,
    config_manager: &storage::ConfigManager,
    (previous_operation_target, code): (String, String),
    revision: u64,
) -> Result<storage::TranslationConfig, String> {
    let _guard = TARGET_SWITCH_LOCK.lock().await;
    let config = config_manager.load().await.map_err(|e| e.to_string())?;
    if revision != current_revision() {
        return Ok(config.translation);
    }
    if code == previous_operation_target {
        return Ok(config.translation);
    }
    if !config.translation.targets.contains(&code) {
        // Settings changed the list during this recording; keep the run on its old target.
        let _ = pipeline.switch_active_translation_target(previous_operation_target);
        return Err("translation_target_not_configured".to_string());
    }
    tracing::info!(
        "translation target switched: {} -> {}",
        previous_operation_target,
        code
    );
    persist_active_target(
        app,
        pipeline,
        config_manager,
        config,
        code,
        previous_operation_target,
        revision,
    )
    .await
}

/// Runs [`cycle_translation_target`] from the hotkey handler, which has only an app handle.
pub fn cycle_translation_target_from_shortcut(app: tauri::AppHandle) {
    // Reserve the target on this key edge, before the following stop freezes the run.
    // Disk I/O and window updates stay off the keyboard thread.
    let Ok((change, revision)) = reserve_target(|| {
        app.state::<PipelineHandle>()
            .cycle_active_translation_target()
    }) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        if let Err(error) = save_cycle(
            &app,
            &app.state::<PipelineHandle>(),
            &app.state::<storage::ConfigManager>(),
            change,
            revision,
        )
        .await
        {
            tracing::warn!("Could not save switched translation target: {}", error);
        }
    });
}

/// Saves `code` as the active target and emits `translation:target-changed` and
/// `config:patch`. If saving fails, the running recording goes back to its previous target.
async fn persist_active_target(
    app: &tauri::AppHandle,
    pipeline: &PipelineHandle,
    config_manager: &storage::ConfigManager,
    mut config: storage::AppConfig,
    code: String,
    previous_operation_target: String,
    revision: u64,
) -> Result<storage::TranslationConfig, String> {
    let previous_config = config.clone();
    config.translation.active_target = code.clone();
    config.target_lang = code.clone();
    if let Err(error) = config_manager.save(&config).await {
        if revision == current_revision() {
            let _ = pipeline.switch_active_translation_target(previous_operation_target);
        }
        let _ = config_manager.save(&previous_config).await;
        return Err(error.to_string());
    }

    if revision != current_revision() {
        return Ok(config.translation);
    }
    let _ = app.emit("translation:target-changed", &code);
    let _ = app.emit(
        "config:patch",
        serde_json::json!({
            "target_lang": code,
            "translation": config.translation.clone(),
        }),
    );
    Ok(config.translation)
}

/// Whether a Switch language shortcut event should move to the next language: only a press
/// while a Translate recording is capturing audio. The key listener already ignores the
/// shortcut at other times; this check covers a press whose release arrives late (a key that
/// is also part of a longer chord fires on release) after the recording has ended.
pub fn switch_language_press_cycles_target(
    event_state: tauri_plugin_global_shortcut::ShortcutState,
    pipeline_state: crate::pipeline::PipelineState,
    is_translate_run: bool,
) -> bool {
    event_state == tauri_plugin_global_shortcut::ShortcutState::Pressed
        && pipeline_state == crate::pipeline::PipelineState::Recording
        && is_translate_run
}

/// Whether a Translate stop key event (the Translate shortcut's first key, plan
/// `translate-pill-and-keys`) should stop the recording: only a press while a Translate
/// recording is capturing audio. A stop key that is part of a longer chord fires on release, so
/// its event can arrive after the recording has already ended; then it does nothing.
pub fn stop_key_press_stops_recording(
    event_state: tauri_plugin_global_shortcut::ShortcutState,
    pipeline_state: crate::pipeline::PipelineState,
    is_translate_run: bool,
) -> bool {
    event_state == tauri_plugin_global_shortcut::ShortcutState::Pressed
        && pipeline_state == crate::pipeline::PipelineState::Recording
        && is_translate_run
}

#[cfg(test)]
mod tests {
    use super::{stop_key_press_stops_recording, switch_language_press_cycles_target};
    use crate::pipeline::PipelineState;
    use tauri_plugin_global_shortcut::ShortcutState;

    #[test]
    fn switch_language_cycles_only_on_a_press_during_a_translate_recording() {
        let pressed = ShortcutState::Pressed;
        assert!(switch_language_press_cycles_target(
            pressed,
            PipelineState::Recording,
            true
        ));
        // A Dictate recording has no languages to switch.
        assert!(!switch_language_press_cycles_target(
            pressed,
            PipelineState::Recording,
            false
        ));
        // Idle, or after the recording has moved on to transcribing.
        assert!(!switch_language_press_cycles_target(
            pressed,
            PipelineState::Idle,
            false
        ));
        assert!(!switch_language_press_cycles_target(
            pressed,
            PipelineState::Transcribing,
            true
        ));
        // Releases never switch.
        assert!(!switch_language_press_cycles_target(
            ShortcutState::Released,
            PipelineState::Recording,
            true
        ));
    }

    #[test]
    fn stop_key_stops_only_a_translate_recording_on_press() {
        let pressed = ShortcutState::Pressed;
        assert!(stop_key_press_stops_recording(
            pressed,
            PipelineState::Recording,
            true
        ));
        // Not a Translate recording: the key belongs to Dictate or to the app.
        assert!(!stop_key_press_stops_recording(
            pressed,
            PipelineState::Recording,
            false
        ));
        // Already stopped (a late event from a key that fired on release).
        assert!(!stop_key_press_stops_recording(
            pressed,
            PipelineState::Transcribing,
            true
        ));
        assert!(!stop_key_press_stops_recording(
            pressed,
            PipelineState::Idle,
            false
        ));
        assert!(!stop_key_press_stops_recording(
            ShortcutState::Released,
            PipelineState::Recording,
            true
        ));
    }
}
