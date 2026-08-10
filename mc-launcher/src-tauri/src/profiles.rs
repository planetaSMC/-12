// profiles.rs
// Cada "perfil" = un minijuego. Define versión de MC, mod loader, mods
// predeterminados y flags de JVM optimizados para ese caso de uso.
//
// Los mods de Fabric se resuelven vía la API pública de Modrinth (gratis, sin
// API key). Para Forge legacy (1.8.9 / 1.9) NO existe todavía instalador
// automático de mods en este esqueleto: ver launch.rs -> install_forge_legacy().

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Loader {
    Vanilla,
    Fabric,
    Forge,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModEntry {
    /// slug del proyecto en Modrinth, ej: "sodium"
    pub modrinth_slug: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub mc_version: String,
    pub loader: Loader,
    /// Ej: "0.15.11" para fabric-loader, o "36.2.39" para forge. None = vanilla.
    pub loader_version: Option<String>,
    pub mods: Vec<ModEntry>,
    pub min_ram_mb: u32,
    pub max_ram_mb: u32,
    /// Flags extra de JVM además de las optimizadas por defecto (Aikar's flags)
    pub extra_jvm_args: Vec<String>,
}

pub fn default_profiles() -> Vec<Profile> {
    vec![
        Profile {
            id: "speedrun-bingo".into(),
            name: "Speedrun Bingo".into(),
            description: "1.16.1 + Fabric, optimizado para runs rápidas y bingo.".into(),
            mc_version: "1.16.1".into(),
            loader: Loader::Fabric,
            loader_version: Some("0.15.11".into()),
            mods: vec![
                m("fabric-api", "Fabric API"),
                m("sodium", "Sodium (rendimiento)"),
                m("lithium", "Lithium (rendimiento del servidor/lógica)"),
                m("speedrunigt", "SpeedrunIGT (timer in-game)"),
                m("standard-settings", "Standard Settings (config estándar de speedrun)"),
                m("atum", "Atum (utilidades de seed/worldgen para runs)"),
            ],
            min_ram_mb: 2048,
            max_ram_mb: 4096,
            extra_jvm_args: vec![],
        },
        Profile {
            id: "pvp-1-8".into(),
            name: "PvP 1.8.9".into(),
            description: "Cliente 1.8.9 optimizado para práctica de PvP (combo/critters).".into(),
            mc_version: "1.8.9".into(),
            loader: Loader::Forge,
            loader_version: Some("11.15.1.2318".into()),
            // En 1.8.9 no hay Fabric; los mods de PvP van vía Forge/CurseForge
            // manual hasta implementar el instalador (ver launch.rs).
            mods: vec![],
            min_ram_mb: 1024,
            max_ram_mb: 3072,
            extra_jvm_args: vec![],
        },
        Profile {
            id: "pvp-1-9".into(),
            name: "PvP 1.9".into(),
            description: "Cliente 1.9 (combate con nuevo sistema de ataque/cooldown).".into(),
            mc_version: "1.9".into(),
            loader: Loader::Forge,
            loader_version: Some("12.16.1.1887".into()),
            mods: vec![],
            min_ram_mb: 1024,
            max_ram_mb: 3072,
            extra_jvm_args: vec![],
        },
    ]
}

fn m(slug: &str, name: &str) -> ModEntry {
    ModEntry {
        modrinth_slug: slug.into(),
        display_name: name.into(),
    }
}

/// Flags de JVM tipo "Aikar's flags", usados por servidores/launchers para
/// reducir stutters de garbage collection. Se aplican a todos los perfiles.
pub fn optimized_jvm_flags() -> Vec<String> {
    vec![
        "-XX:+UseG1GC".into(),
        "-XX:+ParallelRefProcEnabled".into(),
        "-XX:MaxGCPauseMillis=200".into(),
        "-XX:+UnlockExperimentalVMOptions".into(),
        "-XX:+DisableExplicitGC".into(),
        "-XX:+AlwaysPreTouch".into(),
        "-XX:G1NewSizePercent=30".into(),
        "-XX:G1MaxNewSizePercent=40".into(),
        "-XX:G1HeapRegionSize=8M".into(),
        "-XX:G1ReservePercent=20".into(),
        "-XX:G1HeapWastePercent=5".into(),
        "-XX:G1MixedGCCountTarget=4".into(),
        "-XX:InitiatingHeapOccupancyPercent=15".into(),
        "-XX:G1MixedGCLiveThresholdPercent=90".into(),
        "-XX:G1RSetUpdatingPauseTimePercent=5".into(),
        "-XX:SurvivorRatio=32".into(),
        "-XX:+PerfDisableSharedMem".into(),
        "-XX:MaxTenuringThreshold=1".into(),
    ]
}
