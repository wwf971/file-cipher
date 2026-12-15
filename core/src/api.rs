//! The apis of the core, by name (doc/fcph_impl.md#the-apis): every answer is `{ code, message?, data? }`,
//! code 0 a success. The window and the command line's dev server are clients of these alone.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::config::Config;
use crate::error::{Error, Result, invalid, not_found};
use crate::job::{Ask, JobStore};
use crate::kdf::{KDF_DEFAULT, KDF_LIST, kdf_of, key_bytes};
use crate::suite::{SUITE_DEFAULT, SUITE_LIST, suite_of};

pub struct Api {
    pub data_dir: PathBuf,
    pub config: Config,
    pub jobs: JobStore,
}

pub fn answer_ok(data: Value) -> Value {
    json!({ "code": 0, "data": data })
}

pub fn answer_error(error: &Error) -> Value {
    json!({ "code": error.code, "message": error.message })
}

fn path_list_of(param: &Value) -> Result<Vec<PathBuf>> {
    let list: Vec<PathBuf> = param["pathList"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|one| !one.is_empty()).map(PathBuf::from).collect();
    if list.is_empty() {
        return Err(invalid("No file or folder was named."));
    }
    for path in &list {
        if path.symlink_metadata().is_err() {
            return Err(not_found(format!("{} is not found", path.display())));
        }
    }
    Ok(list)
}

fn id_list_of(param: &Value) -> Vec<String> {
    param["idList"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

fn parent_of(path: &Path) -> PathBuf {
    path.parent().filter(|one| !one.as_os_str().is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

impl Api {
    /// the core over a data folder: its `workspace/` holds what the app keeps (its settings, nothing else)
    pub fn open(data_dir: &Path) -> Result<Api> {
        let workspace = data_dir.join(common_data_folder::WORKSPACE);
        std::fs::create_dir_all(&workspace)?;
        Ok(Api { data_dir: data_dir.to_path_buf(), config: Config::open(&workspace)?, jobs: JobStore::default() })
    }

    pub fn call(&self, name: &str, param: &Value) -> Value {
        match self.dispatch(name, param) {
            Ok(data) => answer_ok(data),
            Err(error) => answer_error(&error),
        }
    }

    /// the key of a call, as bytes; never empty
    fn key_of(param: &Value) -> Result<zeroize::Zeroizing<Vec<u8>>> {
        let key = param["key"].as_str().unwrap_or("");
        if key.is_empty() {
            return Err(invalid("There is no key: type one, or make one."));
        }
        Ok(key_bytes(key))
    }

    /// where the files of a call go: the folder it names, else the folder the settings name, else
    /// beside the file they are made of
    fn out_dir(&self, param: &Value, side: &str, beside: &Path) -> Result<PathBuf> {
        let said = param["outputDir"].as_str().unwrap_or("").trim();
        if !said.is_empty() {
            return crate::util::path_expand(said);
        }
        if self.config.text(&format!("{side}.outputMode")) == "folder" {
            let folder = self.config.text(&format!("{side}.outputFolder"));
            if folder.trim().is_empty() {
                return Err(invalid("The settings say one folder for every file, but name none: choose it in the settings."));
            }
            return crate::util::path_expand(folder.trim());
        }
        Ok(parent_of(beside))
    }

    fn encrypt_start(&self, param: &Value) -> Result<Value> {
        let path_list = path_list_of(param)?;
        let key = Self::key_of(param)?;
        let suite = suite_of(param["algorithm"].as_str().unwrap_or(&self.config.text("encrypt.algorithm")))?;
        let kdf = kdf_of(param["kdf"].as_str().unwrap_or(&self.config.text("encrypt.kdf")))?;
        let grouping = param["grouping"].as_str().map(str::to_string).unwrap_or_else(|| self.config.text("encrypt.grouping"));
        // the suffix of the files made: as the call says ('' : none), else the default of the settings
        let extension = match param["extension"].as_str() {
            Some(said) => crate::config::suffix_check(said)?,
            None => self.config.text("encrypt.extension"),
        };
        let group_list: Vec<Vec<PathBuf>> = match grouping.as_str() {
            "together" => vec![path_list],
            "each" => path_list.into_iter().map(|one| vec![one]).collect(),
            other => return Err(invalid(format!("{other} is no way of grouping: each | together"))),
        };
        let mut job_list = Vec::new();
        for source_list in group_list {
            let out_dir = self.out_dir(param, "encrypt", &source_list[0])?;
            job_list.push(self.jobs.add(Ask::Encrypt { source_list, suite, kdf, out_dir, extension: extension.clone() }, key.clone()).view());
        }
        Ok(json!({ "jobList": job_list }))
    }

    fn decrypt_start(&self, param: &Value) -> Result<Value> {
        let key = Self::key_of(param)?;
        // a folder named: the files standing in it (an encrypted file is always one file)
        let mut file_list = Vec::new();
        for path in path_list_of(param)? {
            if path.is_dir() {
                let mut inside: Vec<PathBuf> = std::fs::read_dir(&path)?.filter_map(|one| one.ok().map(|one| one.path())).filter(|one| one.is_file()).collect();
                inside.sort();
                file_list.extend(inside);
            } else {
                file_list.push(path);
            }
        }
        if file_list.is_empty() {
            return Err(invalid("The folder holds no file to decrypt."));
        }
        let mut job_list = Vec::new();
        for file in file_list {
            let out_dir = self.out_dir(param, "decrypt", &file)?;
            job_list.push(self.jobs.add(Ask::Decrypt { file, out_dir }, key.clone()).view());
        }
        Ok(json!({ "jobList": job_list }))
    }

    fn dispatch(&self, name: &str, param: &Value) -> Result<Value> {
        let text = |key: &str| param[key].as_str().unwrap_or("").to_string();
        match name {
            "app/info" => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "platform": std::env::consts::OS,
                "dataDir": self.data_dir.to_string_lossy(),
            })),
            "config/get" => Ok(self.config.view()),
            "config/set" => {
                self.config.set(&text("key"), &param["value"])?;
                Ok(self.config.view())
            }
            "algorithm/list" => Ok(json!({
                "algorithmList": SUITE_LIST.iter().map(|one| json!({ "id": one.id, "label": one.label, "family": one.family, "keyBits": one.key_bits, "note": one.note })).collect::<Vec<Value>>(),
                "algorithmDefault": SUITE_DEFAULT,
                "kdfList": KDF_LIST.iter().map(|one| json!({ "id": one.id, "label": one.label, "note": one.note })).collect::<Vec<Value>>(),
                "kdfDefault": KDF_DEFAULT,
                "keyKindList": crate::keygen::KIND_LIST.iter().map(|one| json!({ "id": one.id, "label": one.label, "note": one.note, "alphabetSize": one.alphabet.len() })).collect::<Vec<Value>>(),
                "charSetList": crate::keygen::CHAR_SET_LIST.iter().map(|one| json!({ "id": one.id, "chars": one.chars, "size": one.alphabet.len() })).collect::<Vec<Value>>(),
            })),
            "key/generate" => {
                let kind = param["kind"].as_str().map(str::to_string).unwrap_or_else(|| self.config.text("key.generateKind"));
                let length = param["length"].as_u64().or_else(|| self.config.get("key.generateLength").as_u64()).unwrap_or(32) as usize;
                // the characters chosen: as the call says, else as the settings do
                let flag = |name: &str, key: &str| param[name].as_bool().or_else(|| self.config.get(key).as_bool()).unwrap_or(true);
                let chosen = crate::keygen::Chosen {
                    lower: flag("lower", "key.generateLower"),
                    upper: flag("upper", "key.generateUpper"),
                    digit: flag("digit", "key.generateDigit"),
                    symbol: param["symbol"].as_bool().or_else(|| self.config.get("key.generateSymbol").as_bool()).unwrap_or(false),
                    is_case_sensitive: flag("isCaseSensitive", "key.generateCaseSensitive"),
                };
                crate::keygen::generate(&kind, length, &chosen)
            }
            "key/measure" => Ok(crate::keygen::measure(&text("key"))),
            "encrypt/start" => self.encrypt_start(param),
            "decrypt/start" => self.decrypt_start(param),
            "job/list" => Ok(json!({ "jobList": self.jobs.list(), "isBusy": self.jobs.is_busy() })),
            "job/stop" => {
                self.jobs.stop(&id_list_of(param))?;
                Ok(json!({}))
            }
            "job/remove" => Ok(json!({ "removeCount": self.jobs.remove(&id_list_of(param)) })),
            "job/regenerate" => {
                let key = Self::key_of(param)?;
                Ok(json!({ "count": self.jobs.regenerate(&id_list_of(param), &key)? }))
            }
            "job/trash" => self.jobs.trash(&id_list_of(param)),
            "job/clear" => Ok(json!({ "removeCount": self.jobs.clear(&text("kind")) })),
            _ => Err(not_found(format!("there is no api {name}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fcph-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// the jobs read until none is waiting or going
    fn wait(api: &Api) -> Vec<Value> {
        for _ in 0..600 {
            let said = api.call("job/list", &json!({}));
            if said["data"]["isBusy"] == false {
                return said["data"]["jobList"].as_array().unwrap().clone();
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("the jobs never ended");
    }

    #[test]
    fn dropped_things_are_encrypted_and_decrypted_by_jobs() {
        let dir = scratch("api-jobs");
        std::fs::create_dir_all(dir.join("in/folder")).unwrap();
        std::fs::write(dir.join("in/folder/a.txt"), b"a").unwrap();
        std::fs::write(dir.join("in/b.txt"), b"b").unwrap();
        let api = Api::open(&dir.join("data")).unwrap();
        // no key: refused, said
        let refused = api.call("encrypt/start", &json!({ "pathList": [dir.join("in/b.txt")], "key": "" }));
        assert_eq!(refused["code"], -1);
        // an encrypted file each (the default), beside what it is made of
        let said = api.call("encrypt/start", &json!({ "pathList": [dir.join("in/folder"), dir.join("in/b.txt")], "key": "a key", "kdf": "pbkdf2-sha512-600k" }));
        assert_eq!(said["code"], 0, "{said}");
        assert_eq!(said["data"]["jobList"].as_array().unwrap().len(), 2);
        let job_list = wait(&api);
        assert!(job_list.iter().all(|one| one["state"] == "done"), "{job_list:?}");
        let sealed: Vec<String> = job_list.iter().map(|one| one["outputList"][0]["path"].as_str().unwrap().to_string()).collect();
        assert!(sealed.iter().all(|one| Path::new(one).parent().unwrap() == dir.join("in")));
        assert_eq!(job_list[0]["sourceList"][0]["isDir"], true);
        // no suffix by default: a name of 16 letters and digits alone
        assert!(sealed.iter().all(|one| Path::new(one).file_name().unwrap().to_string_lossy().len() == 16), "{sealed:?}");
        // a suffix named by the call (a dot typed before it is not part of it); a suffix that may not be: refused
        api.call("job/clear", &json!({}));
        api.call("encrypt/start", &json!({ "pathList": [dir.join("in/b.txt")], "key": "a key", "kdf": "pbkdf2-sha512-600k", "extension": ".dat", "outputDir": dir.join("dat") }));
        let named = wait(&api)[0]["outputList"][0]["name"].as_str().unwrap().to_string();
        assert!(named.ends_with(".dat") && named.len() == 16 + 4, "{named}");
        assert_eq!(api.call("encrypt/start", &json!({ "pathList": [dir.join("in/b.txt")], "key": "a key", "extension": "tar.gz" }))["code"], -1);
        // the default of the settings, when the call names none
        api.call("config/set", &json!({ "key": "encrypt.extension", "value": "bin" }));
        api.call("job/clear", &json!({}));
        api.call("encrypt/start", &json!({ "pathList": [dir.join("in/b.txt")], "key": "a key", "kdf": "pbkdf2-sha512-600k", "outputDir": dir.join("bin") }));
        assert!(wait(&api)[0]["outputList"][0]["name"].as_str().unwrap().ends_with(".bin"));
        api.call("config/set", &json!({ "key": "encrypt.extension", "value": "" }));
        api.call("job/clear", &json!({}));
        assert_eq!(job_list[0]["algorithm"], "aes-256-gcm");
        // all of them in one, with another algorithm, into a folder named
        let said = api.call("encrypt/start", &json!({ "pathList": [dir.join("in/folder"), dir.join("in/b.txt")], "key": "a key", "kdf": "pbkdf2-sha512-600k", "grouping": "together", "algorithm": "aes-twofish-serpent", "outputDir": dir.join("one") }));
        assert_eq!(said["data"]["jobList"].as_array().unwrap().len(), 1);
        let together = wait(&api).last().unwrap().clone();
        assert_eq!((together["fileCount"].as_u64(), together["folderCount"].as_u64()), (Some(2), Some(1)));
        // decrypted: the algorithm found, what was inside back under its names
        api.call("job/clear", &json!({}));
        let said = api.call("decrypt/start", &json!({ "pathList": [together["outputList"][0]["path"]], "key": "a key", "outputDir": dir.join("back") }));
        assert_eq!(said["code"], 0, "{said}");
        let back = wait(&api);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0]["state"], "done", "{back:?}");
        assert_eq!(back[0]["algorithm"], "aes-twofish-serpent");
        assert_eq!(back[0]["outputList"].as_array().unwrap().iter().map(|one| one["name"].as_str().unwrap()).collect::<Vec<_>>(), vec!["folder", "b.txt"]);
        assert_eq!(std::fs::read(dir.join("back/folder/a.txt")).unwrap(), b"a");
        // a wrong key: the job fails and says so; a folder of encrypted files: a job each
        api.call("job/clear", &json!({}));
        api.call("decrypt/start", &json!({ "pathList": [dir.join("one")], "key": "wrong", "outputDir": dir.join("never") }));
        let failed = wait(&api);
        assert_eq!(failed[0]["state"], "failed");
        assert!(failed[0]["problem"].as_str().unwrap().contains("does not open"));
        assert_eq!(api.call("job/remove", &json!({ "idList": [failed[0]["id"]] }))["data"]["removeCount"], 1);
        assert_eq!(api.call("job/list", &json!({}))["data"]["jobList"].as_array().unwrap().len(), 0);
        // nothing of all this was written among the settings (the suffix set and set back: nothing differs from its default)
        let kept = std::fs::read_to_string(dir.join("data/workspace/config.json")).unwrap_or_default();
        assert!(!kept.contains("key\"") && !kept.contains("in/") && !kept.contains("b.txt"), "{kept}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// what a job made, moved away: the job is lost; made again from the paths it was made of, with the
    /// key given then; sent to the Recycle Bin; an input gone: made again, refused, said which
    #[test]
    fn what_went_missing_is_made_again() {
        let dir = scratch("api-again");
        std::fs::create_dir_all(dir.join("in/folder")).unwrap();
        std::fs::write(dir.join("in/folder/a.txt"), b"a").unwrap();
        std::fs::write(dir.join("in/b.txt"), b"b").unwrap();
        let api = Api::open(&dir.join("data")).unwrap();
        let job_of = |id: &Value| api.call("job/list", &json!({}))["data"]["jobList"].as_array().unwrap().iter().find(|one| one["id"] == *id).unwrap().clone();
        api.call("encrypt/start", &json!({ "pathList": [dir.join("in/folder"), dir.join("in/b.txt")], "key": "k", "kdf": "pbkdf2-sha512-600k", "grouping": "together", "outputDir": dir.join("sealed") }));
        let job = wait(&api)[0].clone();
        let id = job["id"].clone();
        let sealed = PathBuf::from(job["outputList"][0]["path"].as_str().unwrap());
        assert_eq!((job["isLost"].as_bool(), job["outputList"][0]["isGone"].as_bool()), (Some(false), Some(false)));
        // there: nothing to make again
        assert_eq!(api.call("job/regenerate", &json!({ "idList": [id], "key": "k" }))["code"], -3);
        // moved away: lost
        std::fs::rename(&sealed, dir.join("moved.bin")).unwrap();
        assert_eq!(job_of(&id)["isLost"], true);
        assert_eq!(job_of(&id)["outputList"][0]["isGone"], true);
        // made again: a key is needed; under the name it had, opening with the key given
        assert_eq!(api.call("job/regenerate", &json!({ "idList": [id], "key": "" }))["code"], -1);
        assert_eq!(api.call("job/regenerate", &json!({ "idList": [id], "key": "k" }))["data"]["count"], 1);
        let again = wait(&api)[0].clone();
        assert_eq!(again["state"], "done", "{again}");
        assert_eq!(again["outputList"][0]["path"].as_str().unwrap(), sealed.to_string_lossy());
        assert_eq!(again["isLost"], false);
        assert_eq!(api.call("job/list", &json!({}))["data"]["jobList"].as_array().unwrap().len(), 1, "the same row, none added");
        // what is inside it opens: decrypted, only the thing that went missing is made again
        api.call("decrypt/start", &json!({ "pathList": [sealed], "key": "k", "outputDir": dir.join("back") }));
        let back = wait(&api).into_iter().find(|one| one["kind"] == "decrypt").unwrap();
        assert_eq!(back["outputList"].as_array().unwrap().len(), 2);
        std::fs::rename(dir.join("back/folder"), dir.join("folder moved")).unwrap();
        std::fs::write(dir.join("back/b.txt"), b"changed by hand").unwrap();
        let back_id = back["id"].clone();
        assert_eq!(job_of(&back_id)["isLost"], true);
        api.call("job/regenerate", &json!({ "idList": [back_id], "key": "k" }));
        wait(&api);
        assert_eq!(std::fs::read(dir.join("back/folder/a.txt")).unwrap(), b"a");
        assert_eq!(std::fs::read(dir.join("back/b.txt")).unwrap(), b"changed by hand");
        assert!(!dir.join("back/b (2).txt").exists() && !dir.join("back/folder (2)").exists());
        assert_eq!(job_of(&back_id)["isLost"], false);
        // into the Recycle Bin (deleted here): the row stays, lost
        let trashed = api.call("job/trash", &json!({ "idList": [back_id] }));
        assert_eq!(trashed["data"]["trashCount"], 2, "{trashed}");
        assert!(!dir.join("back/folder").exists() && !dir.join("back/b.txt").exists());
        assert_eq!(job_of(&back_id)["isLost"], true);
        assert_eq!(api.call("job/trash", &json!({ "idList": [back_id] }))["code"], -3);
        // what it was made of gone: made again, refused, said which
        std::fs::remove_file(&sealed).unwrap();
        std::fs::remove_file(dir.join("in/b.txt")).unwrap();
        api.call("job/regenerate", &json!({ "idList": [id], "key": "k" }));
        let failed = wait(&api).into_iter().find(|one| one["id"] == id).unwrap();
        assert_eq!(failed["state"], "failed");
        assert_eq!(failed["problem"], crate::job::MISSING);
        assert_eq!(failed["missingList"].as_array().unwrap().len(), 1);
        assert!(failed["missingList"][0].as_str().unwrap().ends_with("b.txt"));
        assert!(!sealed.exists());
        // given back, the failed one is made again
        std::fs::write(dir.join("in/b.txt"), b"b").unwrap();
        api.call("job/regenerate", &json!({ "idList": [id], "key": "k" }));
        assert_eq!(wait(&api).into_iter().find(|one| one["id"] == id).unwrap()["state"], "done");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lists_and_keys_are_answered() {
        let dir = scratch("api-lists");
        let api = Api::open(&dir).unwrap();
        let list = api.call("algorithm/list", &json!({}));
        assert_eq!(list["data"]["algorithmList"].as_array().unwrap().len(), SUITE_LIST.len());
        assert_eq!(list["data"]["kdfList"].as_array().unwrap().len(), KDF_LIST.len());
        let made = api.call("key/generate", &json!({}));
        assert_eq!(made["data"]["key"].as_str().unwrap().len(), 32);
        assert_eq!(api.call("key/measure", &json!({ "key": made["data"]["key"] }))["data"]["level"], "strong");
        // the characters as the settings say: case not counted, capitals and digits alone
        api.call("config/set", &json!({ "key": "key.generateCaseSensitive", "value": false }));
        let key = api.call("key/generate", &json!({}))["data"]["key"].as_str().unwrap().to_string();
        assert!(key.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit()), "{key}");
        // … or as the call says
        let key = api.call("key/generate", &json!({ "upper": false, "digit": true, "isCaseSensitive": false }))["data"]["key"].as_str().unwrap().to_string();
        assert!(key.bytes().all(|byte| byte.is_ascii_digit()), "{key}");
        assert_eq!(api.call("key/generate", &json!({ "upper": false, "digit": false }))["code"], -1);
        assert_eq!(api.call("nothing/here", &json!({}))["code"], -2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
