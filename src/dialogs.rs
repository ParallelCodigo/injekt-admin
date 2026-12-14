use crate::Admin;
use gpui::{App, Context, Task, Window};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use std::path::PathBuf;

// rfd requests both handles. GPUI 0.2.2 supplies a real HWND but its Windows
// display_handle() panics. Win32 has no per-window display data to borrow.
struct DialogParent<'a>(&'a Window);

impl HasWindowHandle for DialogParent<'_> {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        HasWindowHandle::window_handle(self.0)
    }
}

impl HasDisplayHandle for DialogParent<'_> {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        #[cfg(windows)]
        {
            Ok(DisplayHandle::windows())
        }
        #[cfg(not(windows))]
        {
            self.0.display_handle()
        }
    }
}

pub(super) struct FilePrompt {
    pub(super) filename: Option<&'static str>,
    filter: Option<(&'static str, &'static [&'static str])>,
}

impl FilePrompt {
    pub(super) fn open() -> Self {
        Self {
            filename: None,
            filter: None,
        }
    }

    pub(super) fn save(filename: &'static str) -> Self {
        Self {
            filename: Some(filename),
            filter: None,
        }
    }

    pub(super) fn filter(
        mut self,
        name: &'static str,
        extensions: &'static [&'static str],
    ) -> Self {
        self.filter = Some((name, extensions));
        self
    }

    pub(super) fn show(self, window: &Window, cx: &App) -> Task<Option<PathBuf>> {
        let mut dialog = rfd::AsyncFileDialog::new().set_parent(&DialogParent(window));
        if let Some((name, extensions)) = self.filter {
            dialog = dialog.add_filter(name, extensions);
        }
        cx.foreground_executor().spawn(async move {
            let file = match self.filename {
                Some(name) => dialog.set_file_name(name).save_file().await,
                None => dialog.pick_file().await,
            };
            file.map(|file| file.path().to_owned())
        })
    }
}

impl Admin {
    // A native dialog can deliver events while it is visible. Release the GPUI
    // update that handled the click before showing it or applying its result.
    fn await_dialog<T: 'static>(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        show: impl FnOnce(&Window, &App) -> Task<T>,
        complete: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let result = show(window, cx);
        cx.spawn_in(window, async move |view, cx| {
            let result = result.await;
            let _ = view.update_in(cx, |admin, window, cx| {
                admin.dialog_open = false;
                complete(admin, result, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn choose_file(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        prompt: FilePrompt,
        selected: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let picker = self.file_picker;
        self.await_dialog(
            window,
            cx,
            move |w, c| picker(prompt, w, c),
            move |a, path, w, c| {
                if let Some(path) = path {
                    selected(a, path, w, c);
                }
            },
        );
    }

    pub(super) fn ask(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        title: &'static str,
        description: &'static str,
        answered: impl FnOnce(&mut Self, bool, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.await_dialog(
            window,
            cx,
            |w, c| {
                let dialog = rfd::AsyncMessageDialog::new()
                    .set_parent(&DialogParent(w))
                    .set_title(title)
                    .set_description(description)
                    .set_level(rfd::MessageLevel::Warning)
                    .set_buttons(rfd::MessageButtons::YesNo);
                c.foreground_executor()
                    .spawn(async move { dialog.show().await })
            },
            move |a, result, w, c| match result {
                rfd::MessageDialogResult::Yes => answered(a, true, w, c),
                rfd::MessageDialogResult::No => answered(a, false, w, c),
                _ => {}
            },
        );
    }
}
