//! The window of File Cipher (doc/fcph_impl_window.md): one window over the core, whose page calls the
//! core's apis through one command (`api_call`); the apis `shell/*` are the window's own (files shown
//! in their folder, read from and put on the clipboard: `shell.rs`). Files dragged over the window and
//! let go there are told to the page (`fcph:drop`), which knows the half they were dropped on.
//!
//! ```text
//! FileCipher.exe            the window (a second start shows the first one's)
//! FileCipher.exe --quit     the copy running asked to end (a delivery replacing its file)
//! ```
//!
//! The data (the settings, nothing else: no key, nothing of what was encrypted): FCPH_DATA_DIR, else
//! where `data-location.yaml` of the default folder says, else the default: the folder `data` beside
//! the folder of the executable (developed: `data-dev/` of the repository).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod shell;

use std::path::PathBuf;
use std::sync::Arc;

use fcph::api::{Api, answer_error, answer_ok};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

pub const MAIN: &str = "main";

fn core_of(app: &AppHandle) -> Arc<Api> {
    Arc::clone(&app.state::<Arc<Api>>())
}

/// an api called by the page: the core's, or the window's own (`shell/*`)
#[tauri::command]
async fn api_call(app: AppHandle, name: String, param: Option<Value>) -> Result<Value, String> {
    let param = param.unwrap_or(Value::Null);
    if name.starts_with("shell/") {
        return Ok(match shell::call(&app, &name, &param).await {
            Ok(data) => answer_ok(data),
            Err(message) => answer_error(&fcph::error::external(message)),
        });
    }
    if name == "app/quit" {
        app.exit(0);
        return Ok(answer_ok(Value::Null));
    }
    let core = core_of(&app);
    tauri::async_runtime::spawn_blocking(move || core.call(&name, &param)).await.map_err(|error| error.to_string())
}

fn data_dir_default() -> PathBuf {
    if cfg!(debug_assertions) {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("data-dev");
    }
    let exe_dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from)).unwrap_or_else(|| PathBuf::from("."));
    exe_dir.parent().map(PathBuf::from).unwrap_or(exe_dir).join("data")
}

fn data_dir() -> PathBuf {
    if let Some(said) = std::env::var_os("FCPH_DATA_DIR") {
        let said = said.to_string_lossy().to_string();
        return fcph::util::path_expand(&said).unwrap_or_else(|_| PathBuf::from(said));
    }
    fcph::util::location_read(&data_dir_default())
}

fn path_list_of(path_list: &[PathBuf]) -> Vec<String> {
    path_list.iter().map(|path| path.to_string_lossy().to_string()).collect()
}

fn main() {
    let arg_list: Vec<String> = std::env::args().collect();
    let is_quit = arg_list.iter().any(|arg| arg == "--quit");
    let data_dir = data_dir();
    let core = match Api::open(&data_dir) {
        Ok(core) => Arc::new(core),
        Err(error) => {
            eprintln!("File Cipher could not open its data folder {}: {}", data_dir.display(), error.message);
            std::process::exit(1);
        }
    };
    let builder = tauri::Builder::default();
    // one copy a data folder: a second start shows the first one's window (or, --quit, ends it). A copy
    // given a data folder of its own (FCPH_DATA_DIR: a test) runs beside it
    let builder = if std::env::var_os("FCPH_DATA_DIR").is_none() {
        builder.plugin(tauri_plugin_single_instance::init(|app, arg_list, _dir| {
            if arg_list.iter().any(|arg| arg == "--quit") {
                app.exit(0);
                return;
            }
            if let Some(window) = app.get_webview_window(MAIN) {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
    } else {
        builder
    };
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(core)
        .invoke_handler(tauri::generate_handler![api_call])
        .setup(move |app| {
            if is_quit {
                // --quit with no copy running: nothing to end
                app.handle().exit(0);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != MAIN {
                return;
            }
            match event {
                // files dragged over the window and let go there: the page marks the half they are over
                // and starts the work of the half they were dropped on (x, y: where, in the window's own pixels)
                WindowEvent::DragDrop(drop) => {
                    let payload = match drop {
                        tauri::DragDropEvent::Enter { paths, position } => json!({ "state": "over", "count": paths.len(), "x": position.x, "y": position.y }),
                        tauri::DragDropEvent::Over { position } => json!({ "state": "over", "x": position.x, "y": position.y }),
                        tauri::DragDropEvent::Drop { paths, position } => json!({ "state": "drop", "pathList": path_list_of(paths), "x": position.x, "y": position.y }),
                        _ => json!({ "state": "leave" }),
                    };
                    let _ = window.app_handle().emit_to(MAIN, "fcph:drop", payload);
                }
                // closed while something is still being encrypted or decrypted: the page asks first
                // (a file half written is taken away when its job is stopped; ended by force it would stay)
                WindowEvent::CloseRequested { api, .. } => {
                    if core_of(window.app_handle()).jobs.is_busy() {
                        api.prevent_close();
                        let _ = window.app_handle().emit_to(MAIN, "fcph:closeAsk", json!({}));
                    }
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("the window of File Cipher could not be opened")
        .run(|app, event| {
            // the app asked to end by the system's own way (the menu of macOS, its key) while something
            // is going: asked first, as a closing window is. An end the app asks for itself (app/quit,
            // --quit) names its code and goes through
            if let RunEvent::ExitRequested { api, code: None, .. } = event {
                if core_of(app).jobs.is_busy() {
                    api.prevent_exit();
                    let _ = app.emit_to(MAIN, "fcph:closeAsk", json!({}));
                }
            }
        });
}
