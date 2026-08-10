// launch.rs
// Orquesta: descargar todo lo necesario del perfil elegido, descargar mods
// predeterminados, y finalmente lanzar el proceso de Java con los argumentos
// correctos (incluye las flags de optimización de profiles.rs).

use crate::auth::MinecraftAccount;
use crate::minecraft::*;
use crate::profiles::{Loader, Profile};
use anyhow::{Context, Result};
use serde_json::Value;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::process::Command;

pub async fn prepare_and_launch(profile: &Profile, account: &MinecraftAccount) -> Result<()> {
    // 1. version json vanilla (siempre se necesita como base)
    let vanilla_json = fetch_version_json(&profile.mc_version).await?;
    download_client_jar(&vanilla_json, &profile.mc_version).await?;
    let mut classpath = download_libraries(&vanilla_json).await?;
    download_assets(&vanilla_json).await?;

    let mut main_class = vanilla_json["mainClass"]
        .as_str()
        .unwrap_or("net.minecraft.client.main.Main")
        .to_string();

    // 2. Loader específico
    match profile.loader {
        Loader::Vanilla => {}
        Loader::Fabric => {
            let loader_version = profile
                .loader_version
                .as_ref()
                .context("perfil Fabric sin loader_version")?;
            let fabric_json = fetch_fabric_profile_json(&profile.mc_version, loader_version).await?;
            main_class = fabric_json["mainClass"].as_str().unwrap_or(&main_class).to_string();

            if let Some(libs) = fabric_json["libraries"].as_array() {
                for lib in libs {
                    if let (Some(name), Some(url)) = (lib["name"].as_str(), lib["url"].as_str()) {
                        if let Some(path) = maven_coord_to_path(name) {
                            let dest = libraries_dir().join(&path);
                            let full_url = format!("{}{}", url.trim_end_matches('/'), format!("/{path}"));
                            let _ = crate::minecraft::download_file_to(&full_url, &dest).await;
                            classpath.push(dest);
                        }
                    }
                }
            }
            download_default_mods(profile).await?;
        }
        Loader::Forge => {
            install_forge_legacy(profile).await?;
            // NOTA: la instalación de Forge legacy (1.8.9/1.9) genera su propio
            // version json bajo versions/<forge_id>/. Para simplificar este
            // esqueleto, dejamos preparado el hook pero el parseo de ese json
            // generado (que difiere levemente entre versiones de Forge viejas)
            // queda como siguiente paso de implementación — ver README.
        }
    }

    let client_jar = versions_dir()
        .join(&profile.mc_version)
        .join(format!("{}.jar", profile.mc_version));
    classpath.push(client_jar);

    let cp_str = std::env::join_paths(classpath.iter())?
        .to_string_lossy()
        .to_string();

    // 3. Argumentos de JVM: RAM + flags optimizadas + extra del perfil
    let mut jvm_args: Vec<String> = vec![
        format!("-Xms{}M", profile.min_ram_mb),
        format!("-Xmx{}M", profile.max_ram_mb),
    ];
    jvm_args.extend(crate::profiles::optimized_jvm_flags());
    jvm_args.extend(profile.extra_jvm_args.clone());
    jvm_args.push("-cp".into());
    jvm_args.push(cp_str);
    jvm_args.push(main_class);

    // 4. Argumentos del juego (auth + versión + assets)
    let game_dir_path = game_dir();
    let assets_index_id = vanilla_json["assetIndex"]["id"].as_str().unwrap_or("legacy");

    let game_args: Vec<String> = vec![
        "--username".into(), account.username.clone(),
        "--version".into(), profile.mc_version.clone(),
        "--gameDir".into(), game_dir_path.to_string_lossy().to_string(),
        "--assetsDir".into(), assets_dir().to_string_lossy().to_string(),
        "--assetIndex".into(), assets_index_id.to_string(),
        "--uuid".into(), account.uuid.clone(),
        "--accessToken".into(), account.access_token.clone(),
        "--userType".into(), "msa".into(),
        "--versionType".into(), "release".into(),
    ];

    let mut all_args = jvm_args;
    all_args.extend(game_args);

    // 5. Lanzar
    Command::new("java")
        .args(&all_args)
        .current_dir(game_dir_path)
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .context("no se pudo iniciar el proceso de Java (¿está instalado y en PATH?)")?;

    Ok(())
}

fn maven_coord_to_path(coord: &str) -> Option<String> {
    // ej: "net.fabricmc:fabric-loader:0.15.11" -> net/fabricmc/fabric-loader/0.15.11/fabric-loader-0.15.11.jar
    let parts: Vec<&str> = coord.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let (group, artifact, version) = (parts[0], parts[1], parts[2]);
    let group_path = group.replace('.', "/");
    Some(format!(
        "{group_path}/{artifact}/{version}/{artifact}-{version}.jar"
    ))
}

/// Descarga los mods predeterminados del perfil desde Modrinth (API pública,
/// sin necesidad de API key) para la versión de MC + loader del perfil.
async fn download_default_mods(profile: &Profile) -> Result<()> {
    let dest_dir = mods_dir(&profile.id);
    tokio::fs::create_dir_all(&dest_dir).await?;

    let client = reqwest::Client::new();
    for m in &profile.mods {
        let url = format!(
            "https://api.modrinth.com/v2/project/{}/version?loaders=[\"fabric\"]&game_versions=[\"{}\"]",
            m.modrinth_slug, profile.mc_version
        );
        let versions: Value = client
            .get(&url)
            .header("User-Agent", "mc-launcher/0.1 (contacto@example.com)")
            .send()
            .await?
            .json()
            .await?;

        if let Some(first) = versions.as_array().and_then(|a| a.first()) {
            if let Some(files) = first["files"].as_array() {
                if let Some(primary) = files.iter().find(|f| f["primary"].as_bool().unwrap_or(false))
                    .or_else(|| files.first())
                {
                    let file_url = primary["url"].as_str().unwrap_or_default();
                    let filename = primary["filename"].as_str().unwrap_or("mod.jar");
                    if !file_url.is_empty() {
                        let dest = dest_dir.join(filename);
                        let _ = crate::minecraft::download_file_to(file_url, &dest).await;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Descarga y ejecuta el instalador oficial de Forge (--installClient) para
/// versiones legacy (1.8.9 / 1.9). Requiere Java en PATH. Este es el mismo
/// binario que Forge distribuye oficialmente en su maven.
async fn install_forge_legacy(profile: &Profile) -> Result<()> {
    let loader_version = profile
        .loader_version
        .as_ref()
        .context("perfil Forge sin loader_version")?;
    let forge_full = format!("{}-{}", profile.mc_version, loader_version);
    let installer_url = format!(
        "https://maven.minecraftforge.net/net/minecraftforge/forge/{forge_full}/forge-{forge_full}-installer.jar"
    );

    let installer_path = game_dir().join("installers").join(format!("forge-{forge_full}-installer.jar"));
    crate::minecraft::download_file_to(&installer_url, &installer_path).await?;

    let status = Command::new("java")
        .args([
            "-jar",
            installer_path.to_string_lossy().as_ref(),
            "--installClient",
            game_dir().to_string_lossy().as_ref(),
        ])
        .status()
        .await
        .context("no se pudo ejecutar el instalador de Forge (¿Java en PATH?)")?;

    if !status.success() {
        anyhow::bail!("El instalador de Forge terminó con error");
    }
    Ok(())
}
