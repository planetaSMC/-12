// auth.rs
// Flujo COMPLETO de autenticación "premium" (cuenta legítima de Microsoft/Mojang):
//   1. Device Code flow con Microsoft (login sin contraseña embebida, el usuario
//      entra a https://microsoft.com/link con un código)
//   2. Intercambio del token de MS por un token de Xbox Live
//   3. Intercambio del token de Xbox Live por un token XSTS
//   4. Intercambio del token XSTS por un token de Minecraft (Bearer)
//   5. Obtención del perfil (uuid + username) para confirmar que la cuenta
//      efectivamente tiene el juego comprado.
//
// NOTA: necesitás registrar tu propia app en https://portal.azure.com (Azure AD)
// con el flujo "Public client / native" y permisos XboxLive.signin offline_access,
// y poner ese client_id abajo. Es gratis y es el mismo mecanismo que usa el
// launcher oficial de Mojang/Microsoft.

use serde::{Deserialize, Serialize};
use std::time::Duration;

const CLIENT_ID: &str = "REEMPLAZAR_CON_TU_AZURE_CLIENT_ID";
const SCOPE: &str = "XboxLive.signin offline_access";

#[derive(Debug, Serialize, Clone)]
pub struct MinecraftAccount {
    pub access_token: String,
    pub uuid: String,
    pub username: String,
    pub refresh_token: String,
}

#[derive(Debug, Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    interval: u64,
    expires_in: u64,
}

#[derive(Debug, Deserialize)]
struct MsTokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XblAuthResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: XblDisplayClaims,
}

#[derive(Debug, Deserialize)]
struct XblDisplayClaims {
    xui: Vec<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct McAuthResponse {
    access_token: String,
}

#[derive(Debug, Deserialize)]
struct McProfileResponse {
    id: String,
    name: String,
}

/// Paso 1: pide el código que el usuario debe ingresar en microsoft.com/link
pub async fn start_device_code() -> anyhow::Result<(String, String, String, u64)> {
    let client = reqwest::Client::new();
    let resp: DeviceCodeResponse = client
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
        .form(&[("client_id", CLIENT_ID), ("scope", SCOPE)])
        .send()
        .await?
        .json()
        .await?;

    Ok((
        resp.device_code,
        resp.user_code,
        resp.verification_uri,
        resp.interval,
    ))
}

/// Paso 2: hace polling hasta que el usuario complete el login en el navegador.
/// Al terminar, encadena Xbox Live -> XSTS -> Minecraft -> perfil.
pub async fn poll_and_login(device_code: String, interval: u64) -> anyhow::Result<MinecraftAccount> {
    let client = reqwest::Client::new();

    let ms_token = loop {
        tokio::time::sleep(Duration::from_secs(interval)).await;

        let resp: MsTokenResponse = client
            .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", CLIENT_ID),
                ("device_code", device_code.as_str()),
            ])
            .send()
            .await?
            .json()
            .await?;

        if let Some(err) = &resp.error {
            if err == "authorization_pending" {
                continue;
            } else {
                anyhow::bail!("Error de autenticación Microsoft: {err}");
            }
        }
        break resp;
    };

    login_chain(&client, &ms_token.access_token, ms_token.refresh_token.unwrap_or_default()).await
}

/// Re-loguea usando el refresh_token guardado (para no pedir login cada vez que se abre el launcher)
pub async fn refresh_login(refresh_token: String) -> anyhow::Result<MinecraftAccount> {
    let client = reqwest::Client::new();

    let resp: MsTokenResponse = client
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", CLIENT_ID),
            ("refresh_token", refresh_token.as_str()),
            ("scope", SCOPE),
        ])
        .send()
        .await?
        .json()
        .await?;

    login_chain(&client, &resp.access_token, resp.refresh_token.unwrap_or(refresh_token)).await
}

async fn login_chain(
    client: &reqwest::Client,
    ms_access_token: &str,
    ms_refresh_token: String,
) -> anyhow::Result<MinecraftAccount> {
    // Xbox Live
    let xbl: XblAuthResponse = client
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&serde_json::json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={ms_access_token}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await?
        .json()
        .await?;

    let user_hash = xbl.display_claims.xui[0]["uhs"]
        .as_str()
        .unwrap_or_default()
        .to_string();

    // XSTS
    let xsts: XblAuthResponse = client
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&serde_json::json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl.token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await?
        .json()
        .await?;

    // Minecraft
    let mc: McAuthResponse = client
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&serde_json::json!({
            "identityToken": format!("XBL3.0 x={user_hash};{}", xsts.token)
        }))
        .send()
        .await?
        .json()
        .await?;

    // Perfil (confirma que la cuenta tiene el juego)
    let profile: McProfileResponse = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&mc.access_token)
        .send()
        .await?
        .json()
        .await?;

    Ok(MinecraftAccount {
        access_token: mc.access_token,
        uuid: profile.id,
        username: profile.name,
        refresh_token: ms_refresh_token,
    })
}
