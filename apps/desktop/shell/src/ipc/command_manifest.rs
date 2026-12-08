/// Single source of truth for every Tauri command exposed by the desktop shell.
macro_rules! for_each_shell_command {
    ($callback:ident) => {
        $callback!(
            acknowledge_search,
            acknowledge_settings_delivery,
            close_session,
            dismiss_launcher,
            invoke_candidate,
            invoke_configuration_menu,
            invoke_context_menu,
            invoke_settings_action,
            open_session,
            open_settings,
            pick_composer_files,
            pick_settings_directory,
            publish_query,
            read_configuration_menu,
            read_context_menu,
            read_keyboard_layout,
            read_localization_resources,
            read_results,
            read_settings,
            read_startup,
            read_startup_diagnostic,
            read_text,
            save_host_settings,
            save_settings,
            search_settings,
            set_extension_enabled,
            set_shortcut_recording,
            set_startup,
            settings_ready,
            settings_window_action,
            view_event
        )
    };
}
