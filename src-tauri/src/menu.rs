use crate::api::TauriEvents;
use app_api::app::unattended::set_unattended_mode;
use app_api::context::AppContext;
use app_api::events::SETTINGS_CHANGED_EVENT;
use app_api::transport::{AppEvents, Call, ConnectionId, MenuHost, WindowId};
use domain_types::error::ApiError;
use domain_types::settings::{APP_SETTINGS_KEY, AppSettings};
use std::error::Error;
use tauri::menu::{CheckMenuItemBuilder, MenuItemBuilder};
use tauri::{
  App, AppHandle, Manager,
  menu::{Menu, MenuEvent, SubmenuBuilder},
};

#[cfg(not(target_os = "linux"))]
use tauri::menu::PredefinedMenuItem;
use tracing::{Instrument, instrument};

/// The menu of the app: the macOS app menu; the menu bar of each window on Windows and Linux where the system title bar
/// stays. A custom title bar on Windows and Linux has none: the page's main menu (`src/lib/main-menu.ts`, ☰ in the
/// title bar) holds the same items and the page handles their keys, so no menu bar sits above the title bar and no
/// accelerator table takes the keys.
///
/// A menu event goes to the main window, named as the command it runs there (`AppCommand` of `src/lib/app-commands.ts`).
#[instrument(skip(app, settings))]
pub fn configure_app_menu(app: &mut App, settings: &AppSettings) -> Result<(), Box<dyn Error>> {
  #[cfg(not(target_os = "macos"))]
  if crate::title_bar::is_custom_title_bar() {
    return Ok(());
  }

  #[cfg(target_os = "macos")]
  let app_name = app.package_info().name.clone();

  #[cfg(target_os = "macos")]
  let mac_menu = {
    let submenu = SubmenuBuilder::new(app, &app_name).about(None).separator();
    // the macOS place of the settings of an app, ⌘,
    let settings_item = MenuItemBuilder::with_id(OPEN_SETTINGS, "Settings…").accelerator("CmdOrCtrl+,").build(app)?;
    let submenu = submenu.item(&settings_item).item(&unattended_mode_item(app, settings)?).separator();

    // Only add update menu item when auto-update feature is enabled
    #[cfg(feature = "auto-update")]
    let submenu = {
      let check_for_updates = MenuItemBuilder::with_id(CHECK_FOR_UPDATES, "Check for Updates…").build(app)?;
      submenu.item(&check_for_updates).separator()
    };

    // our own Quit, not the predefined one: that is `terminate:`, which ends the process with no event to keep it for an
    // IDE (`AppLife::quit`)
    let quit = MenuItemBuilder::with_id(QUIT, format!("Quit {app_name}")).accelerator("CmdOrCtrl+Q").build(app)?;
    &submenu.services().separator().hide().hide_others().show_all().separator().item(&quit).build()?
  };

  let sync_branches = MenuItemBuilder::with_id(SYNC_BRANCHES, "Sync Branches").accelerator("CmdOrCtrl+R").build(app)?;
  // the IntelliJ shortcut
  let update_project = MenuItemBuilder::with_id(UPDATE_PROJECT, "Update Project").accelerator("CmdOrCtrl+T").build(app)?;
  // the main window keeps it checked as the setting is (`set_auto_sync_menu_checked`)
  let auto_sync_checkbox = CheckMenuItemBuilder::with_id(AUTO_SYNC_ON_FOCUS, "Auto-sync on Focus")
    .checked(settings.auto_sync_on_focus)
    .build(app)?;

  let file_menu_builder = SubmenuBuilder::new(app, "File")
    .item(&sync_branches)
    .item(&update_project)
    .separator()
    .item(&auto_sync_checkbox);

  // Windows and Linux: File → Settings…, Ctrl+, and Unattended Mode under it, as the app menu of macOS has them
  #[cfg(not(target_os = "macos"))]
  let file_menu_builder = {
    let settings_item = MenuItemBuilder::with_id(OPEN_SETTINGS, "Settings…").accelerator("CmdOrCtrl+,").build(app)?;
    file_menu_builder.separator().item(&settings_item).item(&unattended_mode_item(app, settings)?)
  };

  let file_menu = &file_menu_builder.build()?;

  #[cfg(not(target_os = "linux"))]
  let edit_menu_builder = SubmenuBuilder::new(app, "Edit").items(&[
    &PredefinedMenuItem::cut(app, None)?,
    &PredefinedMenuItem::copy(app, None)?,
    &PredefinedMenuItem::paste(app, None)?,
  ]);

  #[cfg(target_os = "macos")]
  let edit_menu_builder = edit_menu_builder.item(&PredefinedMenuItem::select_all(app, None)?);

  #[cfg(not(target_os = "linux"))]
  let edit_menu = &edit_menu_builder.build()?;

  // in the order of Safari; the page zooms itself (`useZoom`), WKWebView has no zoom keys
  let actual_size = MenuItemBuilder::with_id("zoom_reset", "Actual Size").accelerator("CmdOrCtrl+0").build(app)?;
  // ⌘+ on macOS (`show_zoom_in_as_plus`)
  let zoom_in = MenuItemBuilder::with_id("zoom_in", ZOOM_IN).accelerator("CmdOrCtrl+=").build(app)?;
  let zoom_out = MenuItemBuilder::with_id("zoom_out", "Zoom Out").accelerator("CmdOrCtrl+-").build(app)?;
  // the command palette of the main window (⌘K): its views, Activity, the commands of the app, a branch
  let command_palette = MenuItemBuilder::with_id(OPEN_COMMAND_PALETTE, "Command Palette…").accelerator("CmdOrCtrl+K").build(app)?;
  // the views of the main window (`MAIN_VIEWS` of `src/stores/main-view.ts`)
  let show_branches = MenuItemBuilder::with_id(SHOW_BRANCHES, "Branches").accelerator("CmdOrCtrl+1").build(app)?;
  let show_reviews = MenuItemBuilder::with_id(SHOW_REVIEWS, "Reviews").accelerator("CmdOrCtrl+2").build(app)?;
  let show_landing = MenuItemBuilder::with_id(SHOW_LANDING, "Landing").accelerator("CmdOrCtrl+3").build(app)?;
  let show_overview = MenuItemBuilder::with_id(SHOW_OVERVIEW, "Overview").accelerator("CmdOrCtrl+4").build(app)?;
  let view_menu_builder = SubmenuBuilder::new(app, VIEW)
    .item(&command_palette)
    .separator()
    .item(&show_branches)
    .item(&show_reviews)
    .item(&show_landing)
    .item(&show_overview)
    .separator()
    .item(&actual_size)
    .item(&zoom_in)
    .item(&zoom_out);

  #[cfg(target_os = "macos")]
  let view_menu_builder = view_menu_builder.separator().item(&PredefinedMenuItem::fullscreen(app, None)?);

  // Windows and Linux: View → Activity, the window of the log (macOS has it in the Window menu)
  #[cfg(not(target_os = "macos"))]
  let view_menu_builder = view_menu_builder.separator().item(&MenuItemBuilder::with_id(OPEN_ACTIVITY, "Activity").build(app)?);

  let view_menu = &view_menu_builder.build()?;

  // the window of the log above the windows of the system
  #[cfg(target_os = "macos")]
  let window_menu = &SubmenuBuilder::new(app, "Window")
    .item(&MenuItemBuilder::with_id(OPEN_ACTIVITY, "Activity").build(app)?)
    .separator()
    .items(&[
      &PredefinedMenuItem::minimize(app, None)?,
      &PredefinedMenuItem::maximize(app, None)?,
      &PredefinedMenuItem::separator(app)?,
      &PredefinedMenuItem::close_window(app, None)?,
    ])
    .build()?;

  let getting_started = MenuItemBuilder::with_id("getting_started", "Getting Started").build(app)?;
  let github_link = MenuItemBuilder::with_id("github_link", "GitHub Repository").build(app)?;
  // `brd install`: the agent CLI on PATH and the skill that tells coding agents about it
  let install_agent_cli = MenuItemBuilder::with_id(INSTALL_AGENT_CLI, "Install Agent CLI…").build(app)?;
  let help_menu_builder = SubmenuBuilder::new(app, "Help").item(&getting_started).item(&install_agent_cli);
  // macOS has it in the app menu
  #[cfg(all(feature = "auto-update", not(target_os = "macos")))]
  let help_menu_builder = help_menu_builder.item(&MenuItemBuilder::with_id(CHECK_FOR_UPDATES, "Check for Updates…").build(app)?);
  let help_menu = &help_menu_builder.separator().item(&github_link).build()?;

  let menu = Menu::with_items(
    app,
    &[
      #[cfg(target_os = "macos")]
      mac_menu,
      file_menu,
      #[cfg(not(target_os = "linux"))]
      edit_menu,
      view_menu,
      #[cfg(target_os = "macos")]
      window_menu,
      help_menu,
    ],
  )?;

  app.set_menu(menu)?;
  #[cfg(target_os = "macos")]
  show_zoom_in_as_plus();
  Ok(())
}

/// Unattended Mode (openspec/specs/repository/unattended-mode/spec.md), checked as the mode is when the menu is built;
/// then as each change of the setting the app sends its windows says (`follow_settings_change`), whichever surface or
/// process switched it, with no window too; the main window checks it as well (`set_unattended_menu_checked`)
fn unattended_mode_item(app: &App, settings: &AppSettings) -> tauri::Result<tauri::menu::CheckMenuItem<tauri::Wry>> {
  CheckMenuItemBuilder::with_id(UNATTENDED_MODE, "Unattended Mode").checked(settings.unattended).build(app)
}

/// What a click of Unattended Mode does: the command of the main window, which switches the mode through the item of
/// the palette with its toasts; with no main window (closed while an IDE keeps the app) the switch through the core
/// itself, to the other state of the mode
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnattendedClick {
  ToMainWindow(&'static str),
  Switch { on: bool },
}

/// A click of Unattended Mode, whose item checked or unchecked itself (`checked_now`): the check it shows again, the
/// mode's until the setting changes, so a switch on that fails leaves no check; and the switch, by the main window when
/// there is one (`main_window`), else of the mode now (`mode_on`)
#[must_use]
pub const fn unattended_click(checked_now: bool, main_window: bool, mode_on: bool) -> (bool, UnattendedClick) {
  let click = if main_window {
    UnattendedClick::ToMainWindow(UNATTENDED_MODE)
  } else {
    UnattendedClick::Switch { on: !mode_on }
  };
  (!checked_now, click)
}

/// The mode a change of the settings tells, when `event` and `payload` are the `settings_changed` of `appSettings`
/// that the app sends its windows (`app_api::events::settings_changed`); none for any other
#[must_use]
pub fn unattended_of_event(event: &str, payload: &serde_json::Value) -> Option<bool> {
  if event != SETTINGS_CHANGED_EVENT || payload.get("key")?.as_str()? != APP_SETTINGS_KEY {
    return None;
  }
  payload.get("value")?.get("unattended")?.as_bool()
}

/// Checks Unattended Mode as the change of the settings the app sends its windows says, a switch of `brd unattended`
/// (the writer takes it from the file) or of a window, from Rust: the item follows the mode with no main window too.
/// The check is posted to the main thread, never waited for: the writer of the settings tells a change of another
/// process on its own thread while a flush on the main thread may wait for it
pub fn follow_settings_change(app: &AppHandle, event: &str, payload: &serde_json::Value) {
  let Some(on) = unattended_of_event(event, payload) else {
    return;
  };
  let handle = app.clone();
  let posted = app.run_on_main_thread(move || {
    if let Err(e) = TauriMenu(handle).set_unattended_checked(on) {
      tracing::error!(error = %e.message, "cannot check Unattended Mode");
    }
  });
  if let Err(e) = posted {
    tracing::error!(error = ?e, "cannot check Unattended Mode");
  }
}

const VIEW: &str = "View";
const ZOOM_IN: &str = "Zoom In";
// the items whose event is their id: the command of the main window; the main window opens the Settings window, as
// it has the current settings to start it from, and the Activity window, as it owns the log
const OPEN_SETTINGS: &str = "open_settings";
const OPEN_ACTIVITY: &str = "open_activity";
const OPEN_COMMAND_PALETTE: &str = "open_command_palette";
const SHOW_BRANCHES: &str = "show_branches";
const SHOW_REVIEWS: &str = "show_reviews";
const SHOW_LANDING: &str = "show_landing";
const SHOW_OVERVIEW: &str = "show_overview";
const SYNC_BRANCHES: &str = "sync_branches";
const UPDATE_PROJECT: &str = "update_project";
const INSTALL_AGENT_CLI: &str = "install_agent_cli";
const CHECK_FOR_UPDATES: &str = "check_for_updates";
const AUTO_SYNC_ON_FOCUS: &str = "auto_sync_on_focus";
/// The check item of Unattended Mode, and the command of the main window it sends
pub const UNATTENDED_MODE: &str = "unattended_mode";
/// Quit of the app menu of macOS: the app exits, or only its windows close while an IDE is connected
#[cfg(target_os = "macos")]
const QUIT: &str = "quit";

/// The native menus of the app (`MenuHost` of app-api): Auto-sync on Focus and Unattended Mode of the main menu, and the window manager's
/// menu of a window, on the main thread, where GDK and Win32 menus live (the commands that call them are synchronous)
pub struct TauriMenu(pub AppHandle);

impl MenuHost for TauriMenu {
  /// Without a native menu (a custom title bar on Windows and Linux, whose main menu reads the setting itself) there is
  /// nothing to check
  fn set_auto_sync_checked(&self, checked: bool) -> Result<(), ApiError> {
    let Some(checkbox) = self
      .0
      .menu()
      .and_then(|menu| menu.get(AUTO_SYNC_ON_FOCUS))
      .and_then(|item| item.as_check_menuitem().cloned())
    else {
      return Ok(());
    };
    checkbox
      .set_checked(checked)
      .map_err(|e| ApiError::internal(format!("Cannot check Auto-sync on Focus: {e}")))
  }

  /// Without a native menu (a custom title bar on Windows and Linux, whose main menu reads the setting itself) there is
  /// nothing to check
  fn set_unattended_checked(&self, checked: bool) -> Result<(), ApiError> {
    let Some(checkbox) = self.0.menu().and_then(|menu| menu.get(UNATTENDED_MODE)).and_then(|item| item.as_check_menuitem().cloned()) else {
      return Ok(());
    };
    checkbox.set_checked(checked).map_err(|e| ApiError::internal(format!("Cannot check Unattended Mode: {e}")))
  }

  fn show_window_menu(&self, window: &WindowId) -> Result<(), ApiError> {
    match self.0.get_webview_window(window.as_str()) {
      Some(window) => show_window_menu(&window),
      None => Ok(()),
    }
  }
}

/// Sends a menu event to the main window, which runs it
fn emit_to_main(app: &AppHandle, event: &str, payload: impl serde::Serialize) {
  match serde_json::to_value(payload) {
    Ok(payload) => TauriEvents(app.clone()).emit_to(&WindowId::main(), event, payload),
    Err(e) => tracing::error!(error = ?e, event, "cannot send a menu event to the main window"),
  }
}

/// Zoom In is `⌘+` on macOS, as in Safari and Electron apps. Tauri builds accelerators from key codes only, and `+` is
/// no key but `⇧=` on most layouts, so the key equivalent is set on the native item: `AppKit` shows `⌘+` and takes `⌘⇧=`
/// (and `⌘+` of the keypad), the page takes `⌘=` (`useZoom`).
#[cfg(target_os = "macos")]
fn show_zoom_in_as_plus() {
  use objc2::MainThreadMarker;
  use objc2_app_kit::NSApplication;
  use objc2_foundation::NSString;

  // the setup runs on the main thread
  let Some(mtm) = MainThreadMarker::new() else {
    tracing::warn!("the menu is built off the main thread, Zoom In keeps ⌘=");
    return;
  };
  let item = NSApplication::sharedApplication(mtm)
    .mainMenu()
    .and_then(|menu| menu.itemWithTitle(&NSString::from_str(VIEW)))
    .and_then(|view| view.submenu())
    .and_then(|view| view.itemWithTitle(&NSString::from_str(ZOOM_IN)));
  if let Some(item) = item {
    // the modifier mask stays ⌘
    item.setKeyEquivalent(&NSString::from_str("+"));
  } else {
    tracing::warn!("Zoom In is not in the View menu, it keeps ⌘=");
  }
}

fn open_url(url: &str) {
  if let Err(e) = tauri_plugin_opener::open_url(url, None::<String>) {
    tracing::error!(error = ?e, url, "failed to open a link");
  }
}

#[expect(clippy::needless_pass_by_value, reason = "signature is dictated by tauri's on_menu_event callback")]
#[instrument(skip(app), fields(menu_id = ?event.id()))]
pub fn handle_menu_event(app: &AppHandle, event: MenuEvent) {
  match event.id().as_ref() {
    "github_link" => open_url("https://github.com/develar/branch-deck"),
    "getting_started" => open_url("https://github.com/develar/branch-deck#getting-started"),
    id @ (SYNC_BRANCHES | UPDATE_PROJECT | OPEN_SETTINGS | OPEN_ACTIVITY | OPEN_COMMAND_PALETTE | SHOW_BRANCHES | SHOW_REVIEWS | SHOW_LANDING | SHOW_OVERVIEW
    | INSTALL_AGENT_CLI | CHECK_FOR_UPDATES) => {
      emit_to_main(app, id, ());
    }
    #[cfg(target_os = "macos")]
    QUIT => app.state::<std::sync::Arc<crate::life::AppLife>>().quit(),
    // one level for all windows: the main window changes it, the settings sync carries it to the others
    id @ ("zoom_in" | "zoom_out" | "zoom_reset") => emit_to_main(app, "zoom", &id["zoom_".len()..]),
    // the item checked itself; the main window saves the setting, and its sync reaches the other windows
    AUTO_SYNC_ON_FOCUS => {
      let checked = app
        .menu()
        .and_then(|menu| menu.get(AUTO_SYNC_ON_FOCUS))
        .and_then(|item| item.as_check_menuitem()?.is_checked().ok());
      if let Some(checked) = checked {
        emit_to_main(app, "auto_sync_on_focus_toggled", checked);
      } else {
        tracing::error!("cannot read the state of Auto-sync on Focus");
      }
    }
    UNATTENDED_MODE => {
      let checkbox = app.menu().and_then(|menu| menu.get(UNATTENDED_MODE)).and_then(|item| item.as_check_menuitem().cloned());
      let checked_now = checkbox.as_ref().and_then(|item| item.is_checked().ok()).unwrap_or_default();
      let ctx = std::sync::Arc::clone(app.state::<std::sync::Arc<AppContext>>().inner());
      let main_window = app.get_webview_window(app_settings::windows::MAIN_WINDOW).is_some();
      let (check, click) = unattended_click(checked_now, main_window, ctx.settings.app().unattended);
      if let Some(checkbox) = checkbox
        && let Err(e) = checkbox.set_checked(check)
      {
        tracing::error!(error = ?e, "cannot check Unattended Mode back");
      }
      match click {
        UnattendedClick::ToMainWindow(command) => emit_to_main(app, command, ()),
        // no window to word a toast: the item follows the change of the setting (`follow_settings_change`)
        UnattendedClick::Switch { on } => {
          tauri::async_runtime::spawn(
            async move {
              if let Err(e) = set_unattended_mode(&ctx, &Call::of_connection(ConnectionId::APP), on).await {
                tracing::error!(error = %e.message, on, "cannot switch Unattended Mode from the menu");
              }
            }
            .in_current_span(),
          );
        }
      }
    }
    _ => {}
  }
}

/// Windows: the system menu at the pointer, its choice posted as `WM_SYSCOMMAND`, as `DefWindowProc` does for a caption
#[cfg(target_os = "windows")]
#[expect(unsafe_code, reason = "Win32: the system menu of the window")]
fn show_window_menu(window: &tauri::WebviewWindow) -> Result<(), ApiError> {
  use windows::Win32::Foundation::{LPARAM, POINT, WPARAM};
  use windows::Win32::UI::WindowsAndMessaging::{
    EnableMenuItem, GetCursorPos, GetSystemMenu, IsIconic, IsZoomed, MF_BYCOMMAND, MF_ENABLED, MF_GRAYED, PostMessageW, SC_MAXIMIZE, SC_MINIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_SYSCOMMAND,
  };
  let hwnd = window.hwnd().map_err(|e| ApiError::internal(e.to_string()))?;
  // SAFETY: `hwnd` is the live window of this webview, and the calls run on its thread (`show_window_menu` of app-api is
  // a synchronous command, which runs on the main thread); `point` outlives the call that writes it
  unsafe {
    let menu = GetSystemMenu(hwnd, false);
    // `DefWindowProc` updates the items only when it opens the menu itself: by the state of the window, as a caption
    let maximized = IsZoomed(hwnd).as_bool();
    let minimized = IsIconic(hwnd).as_bool();
    let state = |enabled: bool| MF_BYCOMMAND | if enabled { MF_ENABLED } else { MF_GRAYED };
    for (command, enabled) in [
      (SC_RESTORE, maximized || minimized),
      (SC_MOVE, !maximized),
      (SC_SIZE, !maximized),
      (SC_MINIMIZE, !minimized),
      (SC_MAXIMIZE, !maximized),
    ] {
      let _ = EnableMenuItem(menu, command, state(enabled));
    }
    let mut point = POINT::default();
    GetCursorPos(&raw mut point).map_err(|e| ApiError::internal(e.to_string()))?;
    let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, point.x, point.y, None, hwnd, None);
    if command.0 != 0 {
      #[expect(clippy::cast_sign_loss, reason = "a menu command id is a positive WORD")]
      let command = command.0 as usize;
      PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(command), LPARAM(0)).map_err(|e| ApiError::internal(e.to_string()))?;
    }
  }
  Ok(())
}

/// Linux: GDK asks the window manager for the menu with the right button press that started it (`last_right_press`):
/// Wayland takes the serial of a real input event, a made-up event would be refused
#[cfg(target_os = "linux")]
fn show_window_menu(window: &tauri::WebviewWindow) -> Result<(), ApiError> {
  use gtk::prelude::WidgetExt;
  let Some(mut event) = crate::title_bar::last_right_press(window.label()) else {
    tracing::warn!(window = window.label(), "no right button press of the webview for the window menu");
    return Ok(());
  };
  let gtk_window = window.gtk_window().map_err(|e| ApiError::internal(e.to_string()))?;
  if let Some(gdk_window) = gtk_window.window()
    && !gdk_window.show_window_menu(&mut event)
  {
    tracing::warn!(window = window.label(), "the window manager has no window menu");
  }
  Ok(())
}

/// macOS has no window menu of the title bar
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
#[expect(clippy::unnecessary_wraps, reason = "the command has one signature on every platform")]
const fn show_window_menu(_window: &tauri::WebviewWindow) -> Result<(), ApiError> {
  Ok(())
}
