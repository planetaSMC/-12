# MC Launcher (esqueleto)

Launcher premium (login oficial Microsoft) con perfiles por minijuego:
**Speedrun Bingo**, **PvP 1.8.9**, **PvP 1.9**. Hecho en Tauri (Rust + JS puro),
pensado para Windows.

## Qué funciona ya

- **Login real** con Microsoft (device code flow) → Xbox Live → XSTS →
  Minecraft, igual que el launcher oficial. No hay ningún bypass de licencia:
  necesitás una cuenta que tenga el juego comprado.
- **Descarga y lanzamiento vanilla completo**: version manifest, client.jar,
  libraries, assets.
- **Perfil Speedrun Bingo (1.16.1 + Fabric)**: descarga Fabric Loader y los
  mods predeterminados (Sodium, Lithium, SpeedrunIGT, Standard Settings, Atum)
  automáticamente desde la API pública de Modrinth.
- **Flags de JVM optimizadas** (estilo "Aikar's flags") aplicadas a todos los
  perfiles para reducir stutter de garbage collection.
- **UI** con tarjetas de perfil y botón "Jugar" por minijuego.

## Qué falta (siguiente etapa, honesto)

1. **Forge legacy (PvP 1.8.9 / 1.9)**: el código ya descarga y corre el
   instalador oficial de Forge (`--installClient`), pero falta parsear el
   version json que ese instalador genera (el formato varía un poco entre
   versiones viejas de Forge) para construir el classpath/mainClass finales.
   Es la pieza más laboriosa que queda.
2. **Mods de PvP para 1.8.9/1.9**: como Fabric no existe para esas versiones,
   los mods van vía Forge. Muchos mods de esa era están solo en CurseForge
   (requiere API key gratuita en https://console.curseforge.com/). Te
   recomiendo mods **legítimos** de utilidad/HUD (no "hacked clients" con
   reach/killaura, que violan los ToS de la mayoría de los servidores) — por
   ejemplo mods de FPS/optimización tipo OptiFine, o mods de información de
   combate.
3. **Progreso de descarga en la UI**: hoy la descarga corre "a ciegas"; falta
   emitir eventos (`window.emit`) desde Rust para mostrar una barra de
   progreso real en vez de solo logs de texto.
4. **Registro de app en Azure**: reemplazá `CLIENT_ID` en `src-tauri/src/auth.rs`
   por el de tu propia app (gratis, 5 min en https://portal.azure.com →
   "App registrations" → tipo "Public client/native", permiso
   `XboxLive.signin`).
5. **Persistencia de sesión**: guardar `refresh_token` en disco (cifrado
   idealmente) para no re-loguear cada vez que se abre el launcher — ya está
   la función `auth::refresh_login`, solo falta guardarlo/leerlo.

## Cómo correrlo (en tu máquina, esto necesita internet y no lo pude
compilar/probar acá porque este entorno no tiene acceso a red)

```powershell
# Requisitos: Rust + Cargo, Node.js, Tauri CLI, Java 17+ (para lanzar MC)
npm install
npm run dev      # modo desarrollo
npm run build    # genera el instalador .exe (NSIS) en src-tauri/target/release/bundle
```

## Estructura

```
mc-launcher/
├── src/                    # frontend (HTML/JS/CSS puro)
│   ├── index.html
│   ├── main.js
│   └── style.css
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json
    └── src/
        ├── main.rs         # comandos expuestos a la UI
        ├── auth.rs         # login Microsoft/Xbox/Minecraft
        ├── minecraft.rs    # descarga de manifest/jar/libs/assets/fabric
        ├── launch.rs       # arma classpath y ejecuta java
        └── profiles.rs     # definición de los 3 perfiles + mods + JVM flags
```

## Agregar un minijuego nuevo

Solo hay que agregar un `Profile` más en `profiles.rs` (versión, loader, mods
de Modrinth por slug). Si es Fabric, los mods se resuelven solos. Si es Forge,
hoy hay que agregarlos manualmente en `mods_dir()` hasta que se resuelva el
punto 2 de arriba.
