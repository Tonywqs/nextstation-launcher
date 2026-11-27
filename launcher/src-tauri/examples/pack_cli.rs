//! 调试用命令行：不打开窗口、不抢焦点，直接跑导入 / 删除的真实代码路径。
//!
//! ```text
//! cargo run --example pack_cli -- import "<root>" "<pack.mrpack>" ["name"]
//! cargo run --example pack_cli -- delete "<root>" "<instance-id>"
//! cargo run --example pack_cli -- trash "<root>" "<instance-id>"
//! cargo run --example pack_cli -- scan "<root>"
//! cargo run --example pack_cli -- search <provider> "<query>" ["<root>"]
//! cargo run --example pack_cli -- versions <provider> <projectId> ["<root>"]
//! cargo run --example pack_cli -- icon "<url>" "<root>"
//! cargo run --example pack_cli -- mcversions "<root>"
//! cargo run --example pack_cli -- cfdebug <modId> "<root>"
//! cargo run --example pack_cli -- cfsearch "<text>" "<root>"
//! cargo run --example pack_cli -- cffiles <modId> "<root>"
//! ```
//!
//! 与 IPC 命令走同一套 `import::run_with` / `instances::delete_instance`，
//! 只是不经过界面。给自动验收与排障用，不随 EXE 发布。

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("import") if args.len() >= 3 => {
            let root = Path::new(&args[1]);
            let pack = &args[2];
            let name = args.get(3).map(String::as_str);
            match nextstation_launcher::import::run_with(root, pack, name, None, None) {
                Ok(result) => println!(
                    "imported: {} -> {} ({} files, {} pending)",
                    result.name, result.path, result.entries, result.pending
                ),
                Err(err) => {
                    eprintln!("import failed: {} ({})", err.code, err.detail);
                    std::process::exit(1);
                }
            }
        }
        Some("delete") if args.len() >= 3 => {
            let root = Path::new(&args[1]);
            let id = &args[2];
            match nextstation_launcher::instances::delete_instance(root, id) {
                Ok((path, freed)) => {
                    println!("deleted: {} ({} bytes)", path.display(), freed);
                    clean_index(root, id);
                }
                Err(err) => {
                    eprintln!("delete failed: {} ({})", err.code(), err.detail());
                    std::process::exit(1);
                }
            }
        }
        Some("scan") if args.len() >= 2 => {
            let root = Path::new(&args[1]);
            match scan(root) {
                Ok(rows) => {
                    for row in rows {
                        println!(
                            "{}|{}|{}|{}|{}",
                            row.id,
                            row.name,
                            row.pack_version.unwrap_or_default(),
                            row.loader.unwrap_or_default(),
                            row.mc_version.unwrap_or_default()
                        );
                    }
                }
                Err(e) => {
                    eprintln!("scan failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("trash") if args.len() >= 3 => {
            let root = Path::new(&args[1]);
            let id = &args[2];
            match nextstation_launcher::instances::trash_instance(root, id) {
                Ok((path, freed)) => {
                    println!("trashed: {} ({} bytes)", path.display(), freed);
                    clean_index(root, id);
                }
                Err(err) => {
                    eprintln!("trash failed: {} ({})", err.code(), err.detail());
                    std::process::exit(1);
                }
            }
        }
        Some("search") if args.len() >= 3 => {
            let provider = &args[1];
            let query = &args[2];
            let root = args.get(3).map(Path::new);
            let key = root.and_then(cf_key);
            let cache = nextstation_launcher::providers::cache::JsonCache::new(
                &std::env::temp_dir().join("nsl-cli-cache"),
            );
            match nextstation_launcher::providers::search(
                provider,
                query,
                5,
                0,
                None,
                None,
                false,
                &cache,
                key.as_deref(),
            ) {
                Ok(page) => {
                    for card in page.items {
                        println!(
                            "{}|{}|{}|{}|icon={}|{}",
                            card.provider,
                            card.id,
                            card.name,
                            card.game_versions.join(","),
                            card.icon_url.is_some(),
                            card.icon_url.clone().unwrap_or_default()
                        );
                    }
                    println!("total={} offset={}", page.total, page.offset);
                }
                Err(e) => {
                    eprintln!("search failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("versions") if args.len() >= 3 => {
            let provider = &args[1];
            let project = &args[2];
            let root = args.get(3).map(Path::new);
            let key = root.and_then(cf_key);
            let cache = nextstation_launcher::providers::cache::JsonCache::new(
                &std::env::temp_dir().join("nsl-cli-cache"),
            );
            match nextstation_launcher::providers::versions(
                provider,
                project,
                false,
                &cache,
                key.as_deref(),
            ) {
                Ok(list) => {
                    for v in list.into_iter().take(8) {
                        println!(
                            "{}|{}|{}|{}",
                            v.version_id,
                            v.version_number,
                            v.game_versions.join(","),
                            v.loaders.join(",")
                        );
                    }
                }
                Err(e) => {
                    eprintln!("versions failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("icon") if args.len() >= 3 => {
            let url = &args[1];
            let root = Path::new(&args[2]);
            let cache = nextstation_launcher::icon_cache::IconCache::new(root);
            match cache.ensure(url) {
                Some(local) => println!("{local}"),
                None => {
                    eprintln!("icon failed: {url}");
                    std::process::exit(1);
                }
            }
        }
        Some("mcversions") if args.len() >= 2 => {
            let root = Path::new(&args[1]);
            let key = cf_key(root);
            let cache = nextstation_launcher::providers::cache::JsonCache::new(root);
            match nextstation_launcher::providers::game_versions(&cache, key.as_deref()) {
                Ok(list) => {
                    println!("count={}", list.len());
                    for v in list.iter().take(10) {
                        println!("{}|{}", v.version, v.kind);
                    }
                }
                Err(e) => {
                    eprintln!("mcversions failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("cfdebug") if args.len() >= 3 => {
            let id = &args[1];
            let root = Path::new(&args[2]);
            let key = match cf_key(root) {
                Some(key) => key,
                None => {
                    eprintln!("no cf key");
                    std::process::exit(1);
                }
            };
            let client = reqwest::blocking::Client::new();
            let value: serde_json::Value = client
                .get(format!("https://api.curseforge.com/v1/mods/{id}"))
                .header("x-api-key", key)
                .send()
                .and_then(|r| r.json())
                .unwrap_or_else(|e| {
                    eprintln!("request failed: {e}");
                    std::process::exit(1);
                });
            println!("logo={}", value["data"]["logo"]);
            println!("screenshots={}", value["data"]["screenshots"]);
        }
        Some("cfsearch") if args.len() >= 3 => {
            let text = &args[1];
            let root = Path::new(&args[2]);
            let key = cf_key(root).unwrap_or_default();
            let client = reqwest::blocking::Client::new();
            let value: serde_json::Value = client
                .get(format!(
                    "https://api.curseforge.com/v1/mods/search?gameId=432&classId=6&searchFilter={}&pageSize=10",
                    text.replace(' ', "+")
                ))
                .header("x-api-key", key)
                .send()
                .and_then(|r| r.json())
                .unwrap_or_default();
            for item in value["data"].as_array().cloned().unwrap_or_default() {
                println!("{}|{}|{}", item["id"], item["name"], item["slug"]);
            }
        }
        Some("cffiles") if args.len() >= 3 => {
            let id = &args[1];
            let root = Path::new(&args[2]);
            let key = cf_key(root).unwrap_or_default();
            let client = reqwest::blocking::Client::new();
            let value: serde_json::Value = client
                .get(format!(
                    "https://api.curseforge.com/v1/mods/{id}/files?pageSize=50"
                ))
                .header("x-api-key", key)
                .send()
                .and_then(|r| r.json())
                .unwrap_or_default();
            for file in value["data"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{}|{}|{}",
                    file["id"], file["fileName"], file["downloadUrl"]
                );
            }
        }
        _ => {
            eprintln!(
                "usage: pack_cli import <root> <pack> [name] | delete <root> <id> | trash <root> <id> | scan <root> | search <provider> <query> [root] | versions <provider> <project> [root] | icon <url> <root> | mcversions <root> | cfdebug <id> <root> | cfsearch <text> <root> | cffiles <id> <root>"
            );
            std::process::exit(2);
        }
    }
}

fn scan(root: &Path) -> Result<Vec<storage::InstanceRow>, String> {
    let db_path = root.join("data").join("runtime").join("index.db");
    let mut db = storage::Db::open(&db_path).map_err(|e| e.to_string())?;
    nextstation_launcher::instances::scan_and_store(
        &mut db,
        &nextstation_launcher::instances::versions_dir(root),
    )
}

/// 只有给了软件根目录才去读 CF Key；没有就是 None，Modrinth 用不到。
fn cf_key(root: &Path) -> Option<String> {
    nextstation_launcher::load_cf_key(root)
}

/// 与 IPC 命令一致：文件删掉后顺手清索引。索引不存在就跳过。
fn clean_index(root: &Path, id: &str) {
    let db_path = root.join("data").join("runtime").join("index.db");
    if !db_path.exists() {
        return;
    }
    match storage::Db::open(&db_path) {
        Ok(mut db) => {
            if let Err(e) = db.remove(id) {
                eprintln!("warn: index cleanup failed: {e}");
            }
        }
        Err(e) => eprintln!("warn: index open failed: {e}"),
    }
}
