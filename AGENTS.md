# GUI development conventions

- Use GPUI for the application's GUI. Do not reintroduce egui, eframe, Tauri, or a webview.
- Preserve the existing pgAdmin-inspired layout, palette, navigation, and tool placement unless the owner explicitly requests a redesign.
- Keep storage operations on the Injekt2 public API and preserve conflict-safe transaction semantics.
- Validate migrations with cargo check, cargo test, and a native Windows startup smoke test before replacing the installed executable.
