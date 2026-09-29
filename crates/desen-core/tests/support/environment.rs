use desen_frame::message::*;

/// Explicit host data for tests. Product code never supplies this environment.
pub fn environment() -> EnvironmentValues {
    EnvironmentValues {
        viewport: Viewport {
            width: 1280.0,
            height: 800.0,
            safe_area: Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
        },
        density: 1.0,
        pointer: PointerKind::Fine,
        touch: false,
        hover: true,
        keyboard: true,
        modality: Modality::Pointer,
        os: Os::Linux,
        shell: ShellKind::Web,
        color_scheme: ColorScheme::Light,
        locale: "en".to_string(),
        direction: Direction::Ltr,
        time_zone: "UTC".to_string(),
        reduced_motion: false,
        reduced_transparency: false,
        contrast: Contrast::Standard,
        text_scale: 1.0,
        window_focused: true,
        fullscreen: false,
        multi_click: None,
        key_repeat: None,
        caret_blink: None,
        scroll_line: None,
        suspended: false,
        clipboard_formats: None,
        permissions: Permissions {
            camera: Permission::Prompt,
            microphone: Permission::Prompt,
            notifications: Permission::Prompt,
        },
    }
}
