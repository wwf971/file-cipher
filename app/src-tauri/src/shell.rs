//! What the window asks of the system for the files it made and takes (doc/fcph_impl_window.md#files):
//! a file shown selected in its folder, files put on the clipboard as a file manager puts them (so
//! they are pasted into a folder, a message, a mail), and the files a file manager put there read.

use clipboard_rs::{Clipboard, ClipboardContext};
use serde_json::{Value, json};
use tauri::AppHandle;

fn path_list_of(param: &Value) -> Vec<String> {
    param["pathList"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

/// a call of the system run on the window's own thread (the clipboard wants it), its answer awaited
async fn on_main<T: Send + 'static>(app: &AppHandle, work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let (send, take) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = send.send(work());
    })
    .map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || take.recv().map_err(|error| error.to_string())?).await.map_err(|error| error.to_string())?
}

fn clipboard() -> Result<ClipboardContext, String> {
    ClipboardContext::new().map_err(|error| format!("the clipboard could not be reached: {error}"))
}

/// a path as the clipboard gives it: a file manager may give an address (`file:///…`)
fn path_of(said: &str) -> String {
    let Some(rest) = said.strip_prefix("file://") else { return said.to_string() };
    // %20 and the like back to their characters
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = if bytes[at] == b'%' { bytes.get(at + 1..at + 3).and_then(|two| std::str::from_utf8(two).ok()).and_then(|two| u8::from_str_radix(two, 16).ok()) } else { None };
        match hex {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    let path = String::from_utf8_lossy(&out).to_string();
    // file:///C:/a on Windows: the drive stands after a slash
    if cfg!(windows) { path.trim_start_matches('/').replace('/', "\\") } else { path }
}

/// the apis `shell/*`: what the window does with files (the core knows no window)
pub async fn call(app: &AppHandle, name: &str, param: &Value) -> Result<Value, String> {
    let path_list = path_list_of(param);
    match name {
        "shell/reveal" => {
            use tauri_plugin_opener::OpenerExt;
            for path in &path_list {
                app.opener().reveal_item_in_dir(path).map_err(|error| error.to_string())?;
            }
            Ok(json!({}))
        }
        "shell/open" => {
            use tauri_plugin_opener::OpenerExt;
            for path in &path_list {
                app.opener().open_path(path, None::<&str>).map_err(|error| error.to_string())?;
            }
            Ok(json!({}))
        }
        // the files themselves, as copied in a file manager: pasted there, or in any program taking files
        "shell/copyFiles" => {
            let count = path_list.len();
            on_main(app, move || clipboard()?.set_files(path_list).map_err(|error| format!("the files could not be put on the clipboard: {error}"))).await?;
            Ok(json!({ "count": count }))
        }
        // the files a file manager put on the clipboard ([] when it holds none: a text, a picture)
        "shell/pasteFiles" => {
            let list = on_main(app, || Ok(clipboard()?.get_files().unwrap_or_default())).await?;
            Ok(json!({ "pathList": list.iter().map(|one| path_of(one)).filter(|one| !one.is_empty()).collect::<Vec<String>>() }))
        }
        "shell/copyText" => {
            let text = param["text"].as_str().unwrap_or("").to_string();
            on_main(app, move || clipboard()?.set_text(text).map_err(|error| format!("the text could not be put on the clipboard: {error}"))).await?;
            Ok(json!({}))
        }
        _ => Err(format!("there is no api {name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::path_of;

    #[test]
    fn an_address_of_the_clipboard_is_made_a_path() {
        assert_eq!(path_of("/Users/me/a b.txt"), "/Users/me/a b.txt");
        if cfg!(windows) {
            assert_eq!(path_of("file:///C:/Users/me/a%20b.txt"), "C:\\Users\\me\\a b.txt");
            assert_eq!(path_of("C:\\Users\\me\\a.txt"), "C:\\Users\\me\\a.txt");
        } else {
            assert_eq!(path_of("file:///Users/me/a%20b.txt"), "/Users/me/a b.txt");
            assert_eq!(path_of("file:///Users/me/%E5%86%99%E7%9C%9F.jpg"), "/Users/me/写真.jpg");
        }
    }
}
