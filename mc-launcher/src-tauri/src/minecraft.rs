// minecraft.rs
// Descarga los archivos oficiales de Mojang necesarios para lanzar una
// versión: version manifest -> version json -> client.jar + libraries +
// assets. También resuelve el "loader json" de Fabric cuando corresponde.

use anyhow::{Context, Result};
use futures_util::StreamExt;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tokio::fs;
use tokio::io::AsyncWriteExt;

const MANIFEST_URL: &str = "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json";

pub fn game_dir() -> PathBuf {
    let base = dirs::data_dir().expect("no se pudo resolver %APPDATA%");
    base.join("mc-launcher")
}

pub fn versions_dir() -> PathBuf {
    game_dir().join("versions")
}
pub fn libraries_dir() -> PathBuf {
    game_dir().join("libraries")
}
pub fn assets_dir() -> PathBuf {
    game_dir().join("assets")
}
pub fn mods_dir(profile_id: &str) -> PathBuf {
    game_dir().join("mods").join(profile_id)
}

/// Versión pública de download_file, usada por launch.rs para bajar mods,
/// libraries de Fabric y el instalador de Forge.
pub async fn download_file_to(url: &str, dest: &Path) -> Result<()> {
    download_file(url, dest).await
}

async fn download_file(url: &str, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).await?;
    }
    if dest.exists() {
        return Ok(()); // ya está descargado (cache simple por existencia)
    }
    let resp = reqwest::get(url).await?.error_for_status()?;
    let mut stream = resp.bytes_stream();
    let mut file = fs::File::create(dest).await?;
    while let Some(chunk) = stream.next().await {
        file.write_all(&chunk?).await?;
    }
    Ok(())
}

/// Devuelve la url del version json oficial para una versión (ej "1.16.1")
pub async fn resolve_version_json_url(mc_version: &str) -> Result<String> {
    let manifest: Value = reqwest::get(MANIFEST_URL).await?.json().await?;
    let versions = manifest["versions"]
        .as_array()
        .context("manifest sin campo versions")?;

    for v in versions {
        if v["id"].as_str() == Some(mc_version) {
            return Ok(v["url"].as_str().unwrap().to_string());
        }
    }
    anyhow::bail!("Versión {mc_version} no encontrada en el manifest de Mojang")
}

pub async fn fetch_version_json(mc_version: &str) -> Result<Value> {
    let url = resolve_version_json_url(mc_version).await?;
    let json: Value = reqwest::get(&url).await?.json().await?;

    let dest = versions_dir().join(mc_version).join(format!("{mc_version}.json"));
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).await?;
    }
    fs::write(&dest, serde_json::to_vec_pretty(&json)?).await?;
    Ok(json)
}

/// Descarga client.jar
pub async fn download_client_jar(version_json: &Value, mc_version: &str) -> Result<PathBuf> {
    let url = version_json["downloads"]["client"]["url"]
        .as_str()
        .context("no hay url de client.jar")?;
    let dest = versions_dir().join(mc_version).join(format!("{mc_version}.jar"));
    download_file(url, &dest).await?;
    Ok(dest)
}

/// Descarga todas las libraries aplicables al SO actual (Windows) y devuelve
/// la lista de paths para armar el classpath.
pub async fn download_libraries(version_json: &Value) -> Result<Vec<PathBuf>> {
    let mut paths = vec![];
    let libs = version_json["libraries"].as_array().context("sin libraries")?;

    for lib in libs {
        // filtro de reglas (os) simplificado: si hay "rules", exigimos que
        // permita "windows" o que no tenga restricción de os.
        if let Some(rules) = lib.get("rules").and_then(|r| r.as_array()) {
            let allowed = rules.iter().any(|r| {
                let action_allow = r["action"].as_str() == Some("allow");
                match r.get("os").and_then(|o| o["name"].as_str()) {
                    Some(os) => action_allow && os == "windows",
                    None => action_allow,
                }
            });
            if !allowed {
                continue;
            }
        }

        if let Some(artifact) = lib["downloads"]["artifact"].as_object() {
            let url = artifact["url"].as_str().unwrap_or_default();
            let rel_path = artifact["path"].as_str().unwrap_or_default();
            if url.is_empty() || rel_path.is_empty() {
                continue;
            }
            let dest = libraries_dir().join(rel_path);
            download_file(url, &dest).await?;
            paths.push(dest);
        }
    }

    Ok(paths)
}

/// Descarga el índice de assets y los objetos (sonidos, texturas, etc.)
pub async fn download_assets(version_json: &Value) -> Result<()> {
    let asset_index_url = version_json["assetIndex"]["url"]
        .as_str()
        .context("sin assetIndex.url")?;
    let index: Value = reqwest::get(asset_index_url).await?.json().await?;

    let objects = index["objects"].as_object().context("sin objects")?;
    let objects_dir = assets_dir().join("objects");

    // Descarga en paralelo controlada (chunks de 16) para no saturar la red.
    let entries: Vec<(String, String)> = objects
        .values()
        .filter_map(|o| o["hash"].as_str().map(|h| h.to_string()))
        .map(|hash| {
            let sub = hash[0..2].to_string();
            (sub, hash)
        })
        .collect();

    for chunk in entries.chunks(16) {
        let mut tasks = vec![];
        for (sub, hash) in chunk {
            let url = format!("https://resources.download.minecraft.net/{sub}/{hash}");
            let dest = objects_dir.join(sub).join(hash);
            tasks.push(download_file(&url, &dest));
        }
        futures_util::future::join_all(tasks).await;
    }

    let indexes_dir = assets_dir().join("indexes");
    fs::create_dir_all(&indexes_dir).await?;
    let index_id = version_json["assetIndex"]["id"].as_str().unwrap_or("legacy");
    fs::write(
        indexes_dir.join(format!("{index_id}.json")),
        serde_json::to_vec_pretty(&index)?,
    )
    .await?;

    Ok(())
}

/// Trae el "loader json" de Fabric para una versión de MC + loader version,
/// y lo mergea conceptualmente con el version json vanilla (Fabric hereda
/// el jar cliente vanilla y agrega sus propias libraries + mainClass).
pub async fn fetch_fabric_profile_json(mc_version: &str, loader_version: &str) -> Result<Value> {
    let url = format!(
        "https://meta.fabricmc.net/v2/versions/loader/{mc_version}/{loader_version}/profile/json"
    );
    let json: Value = reqwest::get(&url).await?.json().await?;
    Ok(json)
}
