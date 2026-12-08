pub mod agent_cli;
pub mod api;
pub mod auto_update;
pub mod backend;
pub mod desktop;
pub mod legacy_model_cache;
pub mod life;
pub mod menu;
pub mod presentation;
pub mod rpm_install;
pub mod services;
pub mod settings;
pub mod title_bar;
pub mod tracing_log;
pub mod warm_start;
pub mod zoom;

#[cfg(test)]
mod api_error_contract_test;
#[cfg(test)]
mod bindings_test;
#[cfg(test)]
mod log_rotation_test;
#[cfg(test)]
mod menu_test;
#[cfg(test)]
mod presentation_test;
#[cfg(test)]
mod rpm_install_test;
#[cfg(test)]
mod title_bar_test;
#[cfg(test)]
mod tracing_log_test;
#[cfg(test)]
mod warm_start_test;
#[cfg(test)]
mod zoom_test;

use app_api::app::life::{BridgeConnections, is_background_start};
use app_api::app::services::{AppServices, ProcessParts, RemoteServices, start_sessions};
use app_api::app::windows::{BuiltPage, epoch_millis, open_script, settings_script, show_when_settled};
use app_api::transport::Desktop;
use auto_update::{AppUpdater, UpdateState};
use services::TauriContext;
use sync_utils::span::in_current_span;
use tauri_specta::Builder;

use app_api::context::AppContext;
use app_api::repository_state::RepositoryStateCache;
use app_api::transport::WindowId;
use git_executor::git_command_executor::GitCommandExecutor;
use life::AppLife;
use menu::{TauriMenu, configure_app_menu, handle_menu_event};
use std::sync::Arc;
use tauri::Manager;
use tauri_plugin_window_state::StateFlags;
use title_bar::{init_title_bar, prepare_title_bar, title_bar_script, with_title_bar};
use zoom::{MIN_WINDOW_HEIGHT, apply_zoom, min_window_width};
// The log plugin is replaced by the devtools plugin in devtools builds; keep the dependency referenced.
#[cfg(feature = "devtools")]
use tauri_plugin_log as _;

/// The commands of the app, for the invoke handler and the TypeScript bindings (`src/lib/bindings.ts`, which
/// `bindings_test` exports, `UPDATE_BINDINGS=1` writes)
fn specta_builder() -> Builder<tauri::Wry> {
  // Unified serde mode: our IPC types are one-directional, so separate `_Serialize`/`_Deserialize`
  // aliases only add noise (and type `Channel<T>` arguments with the wrong phase)
  Builder::<tauri::Wry>::new()
    .disable_serde_phases()
    // every typed command of the registry of app-api (`for_each_command!`), in its order
    .commands(api::typed_commands())
    // the fields of `appSettings` Rust reads, with their defaults: the page takes both from here, so the two never
    // disagree on a default (`src/stores/settings/appSettings.ts`)
    .typ::<domain_types::settings::AppSettings>()
    // how far a fetch or a push is, as the page shows it: the fields of `OperationEvent::Progress` of a fetch, an update
    // and a push (`src/lib/transfer-progress.ts`)
    .typ::<sync_core::transfer_progress::TransferProgress>()
    // what the start hands the main window's page before it subscribes (`window.__BD_MODEL__`, `warm_start`)
    .typ::<domain_types::session::CachedModel>()
    .constant(APP_SETTINGS_DEFAULTS, domain_types::settings::AppSettings::default().to_full())
    // the actions whose start opens a form under the row of their subject in the main window: a review window asks the
    // main window to run them (`src/lib/review-runs.ts`)
    .constant(ROW_FORM_ACTIONS, domain_types::actions::ActionId::row_forms())
}

/// The name of the actions that open a form under their row in the bindings (`ActionId::row_forms`)
const ROW_FORM_ACTIONS: &str = "ROW_FORM_ACTIONS";

/// The name of the defaults of the fields of `appSettings` Rust reads in the bindings (`AppSettings::to_full` of the
/// defaults)
const APP_SETTINGS_DEFAULTS: &str = "APP_SETTINGS_DEFAULTS";

/// The retention of the app's log, the one place that describes it (the docs and the spec point here). `tauri_plugin_log`
/// (`LOG_PLUGIN_VERSION`, its `RotatingFile`) rotates when a write would push the file past `LOG_FILE_BYTES`, within a
/// session too, and when it opens a file already that large: the file is renamed with its date and a new one starts.
/// `KeepSome(n)` keeps `n` dated files beside the current one (`new` removes down to `n`, `rotate` down to `n - 1` and
/// then renames), so the log dir holds the current file and the `LOG_FILES_KEPT` before it, up to 40 MB of lines. A sync
/// of a large repository logs about 100 KB at debug level, so the lines an `operation_id` of Activity names are still
/// there days later. The plugin's default would be 40 KB and `KeepOne`, which deletes the file at the rotation: a few
/// commands' worth. `log_rotation_test.rs` pins the version this describes
#[cfg(not(feature = "devtools"))]
const LOG_FILE_BYTES: u128 = 10 * 1024 * 1024;
#[cfg(not(feature = "devtools"))]
const LOG_FILES_KEPT: usize = 3;
/// The version of `tauri_plugin_log` whose rotation the comment above describes; after an update, read `RotatingFile::new`,
/// `rotate` and `flush` of the new one, correct the comment and move this
#[cfg(test)]
const LOG_PLUGIN_VERSION: &str = "2.10.2";

/// What the window-state plugin restores: the size, the position, maximized and fullscreen; not the decorations (the page
/// draws the title bar) and not the visibility (a window shows once its page drew its content, `show_when_settled`)
fn window_state_flags() -> StateFlags {
  StateFlags::all() - StateFlags::DECORATIONS - StateFlags::VISIBLE
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[expect(clippy::large_stack_frames, reason = "the closure of `tauri::generate_context!` holds the embedded assets and config")]
pub fn run() {
  // the tokens of the sign-ins in the login keychain on macOS (`sync_utils::secret_store`)
  sync_utils::secret_store::enable_keychain();
  let ts_builder = specta_builder();
  // the start of the bridge of an IDE: the backend without a window (`app_api::app::life`)
  let background = is_background_start(&std::env::args_os().skip(1).collect::<Vec<_>>());

  #[cfg(feature = "devtools")]
  let builder = tauri::Builder::default().plugin(tauri_plugin_devtools::init());

  #[cfg(not(feature = "devtools"))]
  let builder = tauri::Builder::default();

  // the devtools plugin sets a subscriber of its own
  #[cfg(not(feature = "devtools"))]
  tracing_log::install();
  // the log an `operation_id` leads to, kept as `LOG_FILE_BYTES` describes
  #[cfg(not(feature = "devtools"))]
  let builder = builder.plugin(
    tauri_plugin_log::Builder::new()
      .level(log::LevelFilter::Debug)
      .max_file_size(LOG_FILE_BYTES)
      .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(LOG_FILES_KEPT))
      .filter(|metadata| {
        // Filter out logs containing default_window_icon in the message
        // This is a workaround since we can't access the message content in the filter
        // So we filter out the specific log that typically contains this data
        !(metadata.target() == "tauri::app" && metadata.level() == log::Level::Info)
      })
      .build(),
  );

  let builder = builder
    .plugin(tauri_plugin_dialog::init())
    // not the decorations: the page draws the title bar (`with_title_bar`), a saved `decorated` would bring the native
    // one back on Windows; not the visibility: a window shows once its title bar is set (`prepare_title_bar`, GTK takes
    // the titlebar of a custom one only before it is shown) and its page drew its content (`sub_window_ready`). Settings
    // opens at its size every time (`SETTINGS_WINDOW_SIZE` of src/lib/settings-window.ts), as System Settings does: a
    // saved size of before would keep the pages of a smaller window
    .plugin(
      tauri_plugin_window_state::Builder::new()
        .with_state_flags(window_state_flags())
        .with_denylist(&[zoom::SETTINGS_WINDOW_LABEL])
        .build(),
    )
    .plugin(tauri_plugin_opener::init())
    .plugin(tauri_plugin_notification::init())
    .plugin(tauri_plugin_clipboard_manager::init());

  #[cfg(feature = "auto-update")]
  let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());

  let app = builder
    // every command of the pages, through the in-process connection of the host (`api::invoke`)
    .invoke_handler(api::invoke)
    .on_menu_event(handle_menu_event)
    // a page that loads again (a reload) starts without the subscriptions of the one before
    .on_page_load(|webview, payload| {
      if payload.event() == tauri::webview::PageLoadEvent::Started {
        api::page_loaded(webview.app_handle(), webview.label());
      }
    })
    .setup(move |app| {
      ts_builder.mount_events(app);
      // the one backend of the user: this process serves the key of the app, or it is a second start, which the backend
      // answers (`backend::claim`); the key of the data directory a bridge of this binary computes too
      // (`app_settings::identity`), which is Tauri's, of the same configuration
      let data_dir = app_settings::identity::app_data_dir();
      if data_dir != app.path().app_data_dir().ok() {
        tracing::error!(?data_dir, tauri = ?app.path().app_data_dir().ok(), "the data directory of the app is not Tauri's: a bridge of this binary keys another socket");
      }
      let listener = match data_dir.as_deref().and_then(backend::key_dir) {
        Some(dir) => match backend::claim(&dir, background) {
          backend::Claim::Backend(listener) => Some(listener),
          backend::Claim::Served => std::process::exit(0),
          backend::Claim::Alone => None,
        },
        None => None,
      };

      let git = GitCommandExecutor::new();
      let repository_state = RepositoryStateCache::new();
      app.manage(git.clone());
      app.manage(repository_state.clone());
      let current_version = app.package_info().version.to_string();
      let remote = Arc::new(RemoteServices::new(&current_version, git.clone(), app.path().app_data_dir().ok()));
      let services = AppServices::new(Arc::new(TauriContext(app.handle().clone())), remote);
      let runtime = tauri::async_runtime::handle().inner().clone();
      // what the sessions, the journals and the writer of the settings tell goes to every connection of the backend once
      // the context exists (`ContextEvents`); the events of the app's own connection are Tauri's
      let context_events = Arc::new(api::ContextEvents::new(app.handle().clone()));
      let told: Arc<dyn app_api::transport::AppEvents> = Arc::clone(&context_events) as Arc<dyn app_api::transport::AppEvents>;
      let events: Arc<dyn app_api::transport::AppEvents> = Arc::new(api::TauriEvents(app.handle().clone()));
      let (sessions, registry) = start_sessions(&services, &runtime, Arc::clone(&told), &git, &repository_state);
      if let Ok(app_cache_dir) = app.path().app_cache_dir() {
        tauri::async_runtime::spawn_blocking(in_current_span(move || legacy_model_cache::remove_legacy_model_cache(&app_cache_dir)));
      }

      let update_state = Arc::new(std::sync::Mutex::new(UpdateState::new(current_version)));

      // the one writer of settings.json and repository-state.json: every window starts from its copy and changes it
      // through `set_setting`
      let app_data_dir = app.path().app_data_dir().unwrap_or_default();
      let settings_service = Arc::new(settings::open_settings(&app_data_dir)?);
      settings::report_save_errors(&settings_service, Arc::clone(&told));
      settings::report_external_changes(&settings_service, told);
      let app_settings = settings_service.app();

      // the title bar of every window, before the menu: a custom one has no native menu bar on Windows and Linux
      init_title_bar(&app_settings);
      configure_app_menu(app, &app_settings)?;

      // the state of the commands of app-api
      let desktop = Arc::new(desktop::TauriDesktop(app.handle().clone()));
      let desktop = Desktop {
        windows: Arc::clone(&desktop) as Arc<dyn app_api::transport::WindowHost>,
        dialog: Arc::clone(&desktop) as Arc<dyn app_api::transport::DialogHost>,
        menu: Arc::new(TauriMenu(app.handle().clone())),
        restart: desktop,
        updater: Arc::new(AppUpdater {
          app: app.handle().clone(),
          state: update_state,
          check_flight: sync_utils::single_flight::SingleFlight::default(),
        }),
        agent_cli: Arc::new(agent_cli::AppAgentCli),
      };
      let ctx = Arc::new(services.into_context(ProcessParts {
        git,
        settings: Arc::clone(&settings_service),
        repository_state,
        sessions,
        registry,
        events,
        desktop,
        runtime,
      }));
      context_events.bind(&ctx);
      app.manage(Arc::clone(&ctx));
      app.manage(settings_service);
      // the life of the process beside its windows; the count of the bridges of an IDE comes from the host of the
      // socket (`backend::serve`)
      let (bridges, connections) = BridgeConnections::channel();
      let life = AppLife::new(app.handle().clone(), background, connections);
      app.manage(Arc::clone(&life));
      let host = backend::serve(app.handle(), ctx, &life, listener, bridges);
      // the connection of the app's own windows to the host, before the first window: the first message of the main
      // page is its subscription (`startup-read` of `pnpm lint:arch`)
      app.manage(backend_host::page::Pages::new(&host));
      life.watch();
      // a SIGTERM quits as Quit does, and one without a window is recorded as the system's kill
      #[cfg(unix)]
      life.watch_terminate();
      // without a window the app checks for its updates itself, as the page of the main window does
      auto_update::check_while_windowless(app.handle());
      if background {
        tracing::info!("started without a window, for an IDE");
      } else {
        build_main_window(app.handle())?;
      }

      Ok(())
    })
    .build(tauri::generate_context!())
    .expect("error while running tauri application");
  // out of the Dock from the start, before the event loop shows the app (`life::set_in_dock`)
  #[cfg(target_os = "macos")]
  let app = {
    let mut app = app;
    if background {
      app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    }
    app
  };
  app.run(|app_handle, event| match event {
    tauri::RunEvent::ExitRequested { code, api, .. } => {
      // the settings changed within the debounce of the writer reach the file first, also when the app stays
      flush_settings(app_handle);
      app_handle.state::<Arc<AppLife>>().exit_requested(code, &api);
    }
    tauri::RunEvent::Exit => {
      // first: a bridge that the end of the app's connection restarts reads it
      app_handle.state::<Arc<AppLife>>().exited();
      flush_settings(app_handle);
      app_handle.state::<Arc<AppLife>>().run_restart();
    }
    // a closed window: its review fetches and its symbol search are stopped, its page state forgotten
    tauri::RunEvent::WindowEvent {
      label,
      event: tauri::WindowEvent::Destroyed,
      ..
    } => {
      api::window_closed(app_handle, &label);
      title_bar::forget_window(&label);
      if label == app_settings::windows::MAIN_WINDOW {
        close_sub_windows(app_handle);
      }
    }
    // a click on the Dock icon or an open of the running app with no window shown: the main window
    #[cfg(target_os = "macos")]
    tauri::RunEvent::Reopen { has_visible_windows, .. } if !has_visible_windows => {
      app_api::app::life::MainWindowHost::show_main(&**app_handle.state::<Arc<AppLife>>());
    }
    _ => {}
  });
}

/// The settings changed within the debounce of the writer, saved before the app quits
fn flush_settings(app_handle: &tauri::AppHandle) {
  if let Some(service) = app_handle.try_state::<Arc<app_settings::service::SettingsService>>()
    && let Err(e) = service.flush()
  {
    tracing::error!(error = %e, "the settings changed last are lost");
  }
}

/// Builds the main window, hidden: it shows once its page drew its first rows (`show_when_settled`). At the start, and
/// again when the app without a window shows it (`AppLife::show_main`)
pub(crate) fn build_main_window(app: &tauri::AppHandle) -> tauri::Result<()> {
  let ctx = app.state::<Arc<AppContext>>();
  let app_settings = ctx.settings.app();
  // the settings and the title bar, before the page's own scripts
  // the main window's page catches up from the version of this snapshot itself (`get_settings_changes`): a reload
  // runs this script again
  let (settings_script, _) = settings_script(&ctx.settings, app_settings::windows::MAIN_WINDOW);
  // the rows of the selected project as its session left them, seeded before the window, whose first sync runs
  // while the webview loads (`warm_start`)
  let model_script = app_settings::projects::selected_project(&ctx.settings).map_or_default(|path| warm_start::model_script(&ctx, &path));
  // the open of the window, which its page settles once it drew its first rows (`sub_window_ready`)
  let open = ctx.sub_windows.next_open(epoch_millis());
  let init_script = format!("{settings_script} {model_script} {} {}", open_script(&open), title_bar_script());

  let zoom = app_settings.zoom;
  let min_width = min_window_width(zoom);
  // the toolbar of the page is the title bar (`with_title_bar`)
  let builder = with_title_bar(
    tauri::WebviewWindowBuilder::new(app, app_settings::windows::MAIN_WINDOW, tauri::WebviewUrl::App("index.html".into()))
      .title("BranchDeck")
      .inner_size(min_width.max(1024.0), 900.0)
      .min_inner_size(min_width, MIN_WINDOW_HEIGHT)
      .initialization_script(&init_script)
      // the native file drop handler would swallow the HTML5 drag and drop of commits (on Windows)
      .disable_drag_drop_handler(),
  );
  // known before the page can load and say it drew its first rows
  let deadline = ctx.sub_windows.built(&WindowId::main(), open, BuiltPage::Main);
  let window = builder.build()?;
  apply_zoom(&window, zoom);
  // built hidden (`with_title_bar`), it shows on its first frame with content, as a sub-window does: never a grey
  // canvas, nor a title row over an empty body
  prepare_title_bar(&window);
  show_when_settled(&ctx, WindowId::main(), deadline);
  Ok(())
}

/// The main window closed: its sub-windows go with it, and the app quits with the last window unless an IDE is connected
/// (`AppLife::exit_requested`). The main window runs what a sub-window asks for (`sub-window-link.ts`), so a sub-window
/// without it would wait for answers that never come.
fn close_sub_windows(app_handle: &tauri::AppHandle) {
  for (label, window) in app_handle.webview_windows() {
    if let Err(e) = window.destroy() {
      tracing::warn!(label, error = %e, "cannot close the sub-window with the main window");
    }
  }
}
