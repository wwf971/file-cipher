//! The command line of File Cipher (doc/fcph_impl.md#the-command-line): the same encryption and
//! decryption as the app's, run here and waited for (a script, a console), and the commands of
//! whoever develops the app.
//!
//! ```text
//! fcph encrypt <file or folder…> [--together] [--algorithm ID] [--kdf ID] [--out DIR] [--ext SUFFIX]   (no suffix unless --ext)
//! fcph decrypt <encrypted file…> [--out DIR]
//! fcph key [--kind chars|readable|hex] [--chars aA0!] [--length 32]   a key made at random, printed
//! fcph algorithms                                                 the algorithms and the ways of stretching a key
//!
//! fcph serve [--port N] [--data DIR]            developed: the apis over http for the page in a browser
//! fcph core-call <api> [json] [--data DIR]      developed: one api of a core opened here
//! ```
//!
//! The key: `--key-file FILE` (its first line), else the variable FCPH_KEY, else `--key TEXT` (which a
//! console remembers and other programs of the machine can read while it runs: for tests).
//! The data folder of the developed commands: `--data`, else FCPH_DATA_DIR, else a folder of the
//! system's temporary files.

use std::path::PathBuf;
use std::sync::Arc;

use fcph::api::Api;
use fcph::kdf::{KDF_DEFAULT, KDF_LIST, Kdf, kdf_of, key_bytes};
use fcph::suite::{SUITE_DEFAULT, SUITE_LIST, suite_of};
use serde_json::{Value, json};

const OPTION_LIST: &[&str] = &["--key", "--key-file", "--algorithm", "--kdf", "--out", "--ext", "--port", "--data", "--kind", "--length", "--chars"];

/// the characters of a key of chosen characters: `--chars aA0!` (a: small letters, A: capitals, 0: digits,
/// !: symbols; default aA0)
fn chosen_of(arg_list: &[String]) -> fcph::keygen::Chosen {
    let said = option(arg_list, "--chars").unwrap_or("aA0");
    fcph::keygen::Chosen { lower: said.contains('a'), upper: said.contains('A'), digit: said.contains('0'), symbol: said.contains('!'), is_case_sensitive: true }
}

fn option<'a>(arg_list: &'a [String], name: &str) -> Option<&'a str> {
    arg_list.iter().position(|arg| arg == name).and_then(|at| arg_list.get(at + 1)).map(String::as_str)
}

fn flag(arg_list: &[String], name: &str) -> bool {
    arg_list.iter().any(|arg| arg == name)
}

/// what is neither an option nor the value of one: the files and folders named
fn rest_of(arg_list: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < arg_list.len() {
        if OPTION_LIST.contains(&arg_list[at].as_str()) {
            at += 2;
        } else if arg_list[at].starts_with("--") {
            at += 1;
        } else {
            out.push(PathBuf::from(&arg_list[at]));
            at += 1;
        }
    }
    out
}

fn fail(message: impl std::fmt::Display) -> i32 {
    eprintln!("{message}");
    2
}

fn data_dir(arg_list: &[String]) -> PathBuf {
    if let Some(said) = option(arg_list, "--data") {
        return PathBuf::from(said);
    }
    if let Some(said) = std::env::var_os("FCPH_DATA_DIR") {
        return PathBuf::from(said);
    }
    std::env::temp_dir().join("fcph-dev-data")
}

fn key_of(arg_list: &[String]) -> Result<zeroize::Zeroizing<Vec<u8>>, String> {
    let said = if let Some(file) = option(arg_list, "--key-file") {
        let text = std::fs::read_to_string(file).map_err(|error| format!("{file} could not be read: {error}"))?;
        text.lines().next().unwrap_or("").to_string()
    } else if let Ok(text) = std::env::var("FCPH_KEY") {
        text
    } else {
        option(arg_list, "--key").unwrap_or("").to_string()
    };
    if said.is_empty() {
        return Err("there is no key: --key-file FILE, the variable FCPH_KEY, or --key TEXT".into());
    }
    Ok(key_bytes(&said))
}

fn encrypt(arg_list: &[String]) -> i32 {
    let source_list = rest_of(arg_list);
    if source_list.is_empty() {
        return fail("which files or folders");
    }
    let key = match key_of(arg_list) {
        Ok(key) => key,
        Err(message) => return fail(message),
    };
    let (suite, kdf) = match (suite_of(option(arg_list, "--algorithm").unwrap_or(SUITE_DEFAULT)), kdf_of(option(arg_list, "--kdf").unwrap_or(KDF_DEFAULT))) {
        (Ok(suite), Ok(kdf)) => (suite, kdf),
        (Err(error), _) | (_, Err(error)) => return fail(error),
    };
    // the suffix: none, unless --ext names one
    let extension = match fcph::config::suffix_check(option(arg_list, "--ext").unwrap_or("")) {
        Ok(said) => said,
        Err(error) => return fail(error),
    };
    let extension = extension.as_str();
    let group_list: Vec<Vec<PathBuf>> = if flag(arg_list, "--together") { vec![source_list] } else { source_list.into_iter().map(|one| vec![one]).collect() };
    let mut code = 0;
    for group in group_list {
        let out_dir = option(arg_list, "--out").map(PathBuf::from).unwrap_or_else(|| group[0].parent().filter(|one| !one.as_os_str().is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")));
        match fcph::work::encrypt(&group, &key, suite, kdf, &out_dir, extension, None, &|_, _| {}, &|| false) {
            Ok(done) => println!("{}", done.output.display()),
            Err(error) => code = fail(format!("{}: {error}", group[0].display())),
        }
    }
    code
}

fn decrypt(arg_list: &[String]) -> i32 {
    let file_list = rest_of(arg_list);
    if file_list.is_empty() {
        return fail("which encrypted files");
    }
    let key = match key_of(arg_list) {
        Ok(key) => key,
        Err(message) => return fail(message),
    };
    let order: Vec<&'static Kdf> = KDF_LIST.iter().collect();
    let mut code = 0;
    for file in file_list {
        let out_dir = option(arg_list, "--out").map(PathBuf::from).unwrap_or_else(|| file.parent().filter(|one| !one.as_os_str().is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")));
        match fcph::work::decrypt(&file, &key, &order, &out_dir, None, &|_, _| {}, &|| false) {
            Ok(done) => {
                for top in &done.top_list {
                    println!("{}", top.path.display());
                }
                eprintln!("{}: {} ({})", file.display(), done.suite.label, done.kdf.label);
            }
            Err(error) => code = fail(format!("{}: {error}", file.display())),
        }
    }
    code
}

fn serve(arg_list: &[String]) -> i32 {
    let port: u16 = option(arg_list, "--port").and_then(|said| said.parse().ok()).unwrap_or(45450);
    let server = match tiny_http::Server::http(("127.0.0.1", port)) {
        Ok(server) => Arc::new(server),
        Err(error) => return fail(format!("the port {port} could not be listened on: {error}")),
    };
    let core = match Api::open(&data_dir(arg_list)) {
        Ok(core) => Arc::new(core),
        Err(error) => return fail(error),
    };
    println!("fcph serve: http://127.0.0.1:{port}/api (POST {{ name, param }}), data in {}", core.data_dir.display());
    let mut worker_list = Vec::new();
    for _ in 0..4 {
        let (server, core) = (Arc::clone(&server), Arc::clone(&core));
        worker_list.push(std::thread::spawn(move || {
            let header = |key: &str, value: &str| tiny_http::Header::from_bytes(key.as_bytes(), value.as_bytes()).unwrap();
            loop {
                let Ok(mut request) = server.recv() else { break };
                let mut body = Vec::new();
                let _ = request.as_reader().read_to_end(&mut body);
                let (status, answer) = if request.method() == &tiny_http::Method::Options {
                    (204, String::new())
                } else if request.url().starts_with("/api") {
                    let said: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                    (200, core.call(said["name"].as_str().unwrap_or(""), &said["param"]).to_string())
                } else {
                    (404, String::new())
                };
                let response = tiny_http::Response::from_string(answer)
                    .with_status_code(status)
                    .with_header(header("Content-Type", "application/json; charset=utf-8"))
                    .with_header(header("Access-Control-Allow-Origin", "*"))
                    .with_header(header("Access-Control-Allow-Headers", "content-type"))
                    .with_header(header("Cache-Control", "no-store"));
                let _ = request.respond(response);
            }
        }));
    }
    for worker in worker_list {
        let _ = worker.join();
    }
    0
}

const HELP: &str = "fcph encrypt <file or folder…> [--together] [--algorithm ID] [--kdf ID] [--out DIR] [--ext SUFFIX]
fcph decrypt <encrypted file…> [--out DIR]
fcph key [--kind chars|readable|hex] [--chars aA0!] [--length 32]
fcph algorithms
the key: --key-file FILE (its first line), else the variable FCPH_KEY, else --key TEXT";

fn main() {
    let arg_list: Vec<String> = std::env::args().skip(1).collect();
    let rest = arg_list.get(1..).unwrap_or(&[]);
    let code = match arg_list.first().map(String::as_str) {
        Some("encrypt") => encrypt(rest),
        Some("decrypt") => decrypt(rest),
        Some("key") => match fcph::keygen::generate(option(rest, "--kind").unwrap_or(fcph::keygen::KIND_DEFAULT), option(rest, "--length").and_then(|said| said.parse().ok()).unwrap_or(32), &chosen_of(rest)) {
            Ok(made) => {
                println!("{}", made["key"].as_str().unwrap_or(""));
                0
            }
            Err(error) => fail(error),
        },
        Some("algorithms") => {
            for suite in SUITE_LIST {
                println!("{:<26} {:<34} {}", suite.id, suite.label, suite.note);
            }
            println!();
            for kdf in KDF_LIST {
                println!("{:<26} {:<34} {}", kdf.id, kdf.label, kdf.note);
            }
            0
        }
        Some("serve") => serve(rest),
        Some("core-call") => match Api::open(&data_dir(rest)) {
            Ok(core) => {
                let param: Value = rest.get(1).filter(|one| !one.starts_with("--")).and_then(|text| serde_json::from_str(text).ok()).unwrap_or(json!({}));
                let answer = core.call(rest.first().map(String::as_str).unwrap_or(""), &param);
                println!("{}", serde_json::to_string_pretty(&answer).unwrap_or_default());
                if answer["code"] == 0 { 0 } else { 1 }
            }
            Err(error) => fail(error),
        },
        _ => {
            println!("{HELP}");
            if arg_list.is_empty() || arg_list[0] == "help" || arg_list[0] == "--help" { 0 } else { 2 }
        }
    };
    std::process::exit(code);
}
