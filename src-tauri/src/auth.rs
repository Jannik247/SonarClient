use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use url::Url;

const AUTHORIZE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBOX_USER_AUTHENTICATE: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XBOX_XSTS_AUTHORIZE: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MINECRAFT_LOGIN_WITH_XBOX: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MINECRAFT_PROFILE: &str = "https://api.minecraftservices.com/minecraft/profile";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserLoginStart {
    pub authorize_url: String,
    pub state: String,
    pub code_verifier: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthenticatedAccount {
    pub name: String,
    pub uuid: String,
    pub minecraft_access_token: String,
    pub microsoft_refresh_token: Option<String>,
    pub expires_in: u64,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XboxAuthResponse {
    token: String,
    display_claims: HashMap<String, Vec<HashMap<String, String>>>,
}

#[derive(Debug, Deserialize)]
struct MinecraftAuthResponse {
    access_token: String,
    expires_in: u64,
}

#[derive(Debug, Deserialize)]
struct MinecraftProfile {
    id: String,
    name: String,
}

pub async fn refresh_login(client_id: &str, refresh_token: &str) -> Result<AuthenticatedAccount, String> {
    let response = Client::new()
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .map_err(|err| format!("Microsoft Token konnte nicht erneuert werden: {err}"))?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Microsoft Token Refresh Fehler ({status}): {body}"));
    }

    let token: TokenResponse = response
        .json()
        .await
        .map_err(|err| format!("Microsoft Refresh Antwort war ungueltig: {err}"))?;
    exchange_microsoft_token(&token.access_token, token.refresh_token.or_else(|| Some(refresh_token.to_string()))).await
}

pub fn begin_browser_login(client_id: &str, redirect_uri: &str) -> Result<BrowserLoginStart, String> {
    let state = UuidLike::new();
    let code_verifier = format!("{}{}{}", UuidLike::new(), UuidLike::new(), UuidLike::new());
    let code_challenge = pkce_challenge(&code_verifier);
    let mut url = Url::parse(AUTHORIZE_URL).map_err(|err| format!("Microsoft Login URL ist ungueltig: {err}"))?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_mode", "query")
        .append_pair("scope", "XboxLive.signin offline_access")
        .append_pair("state", &state)
        .append_pair("prompt", "select_account")
        .append_pair("code_challenge", &code_challenge)
        .append_pair("code_challenge_method", "S256");

    Ok(BrowserLoginStart {
        authorize_url: url.to_string(),
        state,
        code_verifier,
    })
}

pub async fn exchange_auth_code(
    client_id: &str,
    redirect_uri: &str,
    code: &str,
    code_verifier: &str,
) -> Result<AuthenticatedAccount, String> {
    let response = Client::new()
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("code_verifier", code_verifier),
        ])
        .send()
        .await
        .map_err(|err| format!("Microsoft Code konnte nicht getauscht werden: {err}"))?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Microsoft Token Fehler ({status}): {body}"));
    }

    let token: TokenResponse = response
        .json()
        .await
        .map_err(|err| format!("Microsoft Token war ungueltig: {err}"))?;
    exchange_microsoft_token(&token.access_token, token.refresh_token).await
}

async fn exchange_microsoft_token(
    microsoft_access_token: &str,
    refresh_token: Option<String>,
) -> Result<AuthenticatedAccount, String> {
    let client = Client::new();
    let (xbox_token, user_hash) = xbox_token(&client, microsoft_access_token).await?;
    let xsts_token = xsts_token(&client, &xbox_token).await?;
    let minecraft_token = minecraft_token(&client, &user_hash, &xsts_token).await?;
    let profile = minecraft_profile(&client, &minecraft_token.access_token).await?;

    Ok(AuthenticatedAccount {
        name: profile.name,
        uuid: profile.id,
        minecraft_access_token: minecraft_token.access_token,
        microsoft_refresh_token: refresh_token,
        expires_in: minecraft_token.expires_in,
    })
}

async fn xbox_token(client: &Client, microsoft_access_token: &str) -> Result<(String, String), String> {
    let response = client
        .post(XBOX_USER_AUTHENTICATE)
        .json(&json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={microsoft_access_token}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|err| format!("Xbox Login fehlgeschlagen: {err}"))?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Xbox Login Fehler ({status}): {body}"));
    }

    let xbox: XboxAuthResponse = response
        .json()
        .await
        .map_err(|err| format!("Xbox Login Antwort war ungueltig: {err}"))?;
    let user_hash = xbox
        .display_claims
        .get("xui")
        .and_then(|items| items.first())
        .and_then(|item| item.get("uhs"))
        .cloned()
        .ok_or_else(|| "Xbox Login enthielt keinen User-Hash.".to_string())?;

    Ok((xbox.token, user_hash))
}

async fn xsts_token(client: &Client, xbox_token: &str) -> Result<String, String> {
    let response = client
        .post(XBOX_XSTS_AUTHORIZE)
        .json(&json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbox_token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|err| format!("XSTS Login fehlgeschlagen: {err}"))?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("XSTS Login Fehler ({status}): {body}"));
    }

    let xsts: XboxAuthResponse = response
        .json()
        .await
        .map_err(|err| format!("XSTS Antwort war ungueltig: {err}"))?;
    Ok(xsts.token)
}

async fn minecraft_token(client: &Client, user_hash: &str, xsts_token: &str) -> Result<MinecraftAuthResponse, String> {
    let response = client
        .post(MINECRAFT_LOGIN_WITH_XBOX)
        .json(&json!({
            "identityToken": format!("XBL3.0 x={user_hash};{xsts_token}")
        }))
        .send()
        .await
        .map_err(|err| format!("Minecraft Login fehlgeschlagen: {err}"))?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Minecraft Login Fehler ({status}): {body}"));
    }

    response
        .json()
        .await
        .map_err(|err| format!("Minecraft Token war ungueltig: {err}"))
}

async fn minecraft_profile(client: &Client, access_token: &str) -> Result<MinecraftProfile, String> {
    let response = client
        .get(MINECRAFT_PROFILE)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|err| format!("Minecraft Profil konnte nicht geladen werden: {err}"))?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("Minecraft Profil Fehler ({status}): {body}"));
    }

    response
        .json()
        .await
        .map_err(|err| format!("Minecraft Profil war ungueltig: {err}"))
}

fn pkce_challenge(code_verifier: &str) -> String {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;
    use sha2::{Digest, Sha256};

    let digest = Sha256::digest(code_verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

struct UuidLike;

impl UuidLike {
    fn new() -> String {
        uuid::Uuid::new_v4().as_simple().to_string()
    }
}
