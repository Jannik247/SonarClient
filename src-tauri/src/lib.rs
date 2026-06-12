mod auth;
mod minecraft;

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

const DEFAULT_MICROSOFT_CLIENT_ID: &str = "9604d2ca-ee80-4c5d-8446-e422fab1a763";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Account {
    id: String,
    name: String,
    kind: String,
    added_at: String,
    uuid: Option<String>,
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Profile {
    id: String,
    name: String,
    loader: String,
    version: String,
    loader_version: String,
    memory: u16,
    server: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Settings {
    client_id: String,
    redirect_uri: String,
    minecraft_dir: String,
    java_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LauncherState {
    accounts: Vec<Account>,
    profiles: Vec<Profile>,
    settings: Settings,
    logs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ServerEntry {
    name: String,
    ip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BrowserLoginResult {
    message: String,
    account_id: String,
    state: LauncherState,
}

impl Default for LauncherState {
    fn default() -> Self {
        Self {
            accounts: vec![],
            profiles: vec![
                Profile {
                    id: Uuid::new_v4().to_string(),
                    name: "Sonar 1.21.11".to_string(),
                    loader: "Fabric".to_string(),
                    version: "1.21.11".to_string(),
                    loader_version: "latest".to_string(),
                    memory: 4096,
                    server: "localhost".to_string(),
                },
                Profile {
                    id: Uuid::new_v4().to_string(),
                    name: "Vanilla Latest".to_string(),
                    loader: "Vanilla".to_string(),
                    version: "latest-release".to_string(),
                    loader_version: "".to_string(),
                    memory: 3072,
                    server: "".to_string(),
                },
            ],
            settings: Settings {
                client_id: DEFAULT_MICROSOFT_CLIENT_ID.to_string(),
                redirect_uri: "http://localhost:53643/callback".to_string(),
                minecraft_dir: ".sonarclient/minecraft".to_string(),
                java_path: "java".to_string(),
            },
            logs: vec!["SonarClient bereit.".to_string()],
        }
    }
}

fn state_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("AppData konnte nicht ermittelt werden: {err}"))?;
    fs::create_dir_all(&dir).map_err(|err| format!("AppData konnte nicht erstellt werden: {err}"))?;
    Ok(dir.join("state.json"))
}

fn load_state_inner(app: &AppHandle) -> Result<LauncherState, String> {
    let path = state_path(app)?;
    if !path.exists() {
        let state = LauncherState::default();
        save_state_inner(app, &state)?;
        return Ok(state);
    }
    let raw = fs::read_to_string(&path).map_err(|err| format!("State konnte nicht gelesen werden: {err}"))?;
    let mut state: LauncherState = serde_json::from_str(&raw).map_err(|err| format!("State JSON ist kaputt: {err}"))?;
    if state.settings.client_id.trim().is_empty() {
        state.settings.client_id = DEFAULT_MICROSOFT_CLIENT_ID.to_string();
        save_state_inner(app, &state)?;
    }
    Ok(state)
}

fn save_state_inner(app: &AppHandle, state: &LauncherState) -> Result<(), String> {
    let path = state_path(app)?;
    let raw = serde_json::to_string_pretty(state).map_err(|err| format!("State JSON Fehler: {err}"))?;
    fs::write(path, raw).map_err(|err| format!("State konnte nicht gespeichert werden: {err}"))
}

#[tauri::command]
fn load_state(app: AppHandle) -> Result<LauncherState, String> {
    load_state_inner(&app)
}

#[tauri::command]
fn save_profile(app: AppHandle, profile: Profile) -> Result<LauncherState, String> {
    let mut state = load_state_inner(&app)?;
    if let Some(existing) = state.profiles.iter_mut().find(|item| item.id == profile.id) {
        *existing = profile.clone();
    } else {
        state.profiles.push(profile.clone());
    }
    state.logs.push(format!("Profil gespeichert: {}", profile.name));
    save_state_inner(&app, &state)?;
    Ok(state)
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> Result<LauncherState, String> {
    let mut state = load_state_inner(&app)?;
    state.settings = settings;
    if state.settings.client_id.trim().is_empty() {
        state.settings.client_id = DEFAULT_MICROSOFT_CLIENT_ID.to_string();
    }
    state.logs.push("Launcher Einstellungen gespeichert.".to_string());
    save_state_inner(&app, &state)?;
    Ok(state)
}

#[tauri::command]
fn create_profile(app: AppHandle) -> Result<LauncherState, String> {
    let mut state = load_state_inner(&app)?;
    let profile = Profile {
        id: Uuid::new_v4().to_string(),
        name: "Neues Profil".to_string(),
        loader: "Fabric".to_string(),
        version: "latest-release".to_string(),
        loader_version: "latest".to_string(),
        memory: 4096,
        server: String::new(),
    };
    state.logs.push("Neues Profil erstellt.".to_string());
    state.profiles.push(profile);
    save_state_inner(&app, &state)?;
    Ok(state)
}

#[tauri::command]
fn delete_profile(app: AppHandle, id: String) -> Result<LauncherState, String> {
    let mut state = load_state_inner(&app)?;
    state.profiles.retain(|profile| profile.id != id);
    state.logs.push("Profil geloescht.".to_string());
    save_state_inner(&app, &state)?;
    Ok(state)
}

#[tauri::command]
fn remove_account(app: AppHandle, id: String) -> Result<LauncherState, String> {
    let mut state = load_state_inner(&app)?;
    state.accounts.retain(|account| account.id != id);
    state.logs.push("Account entfernt.".to_string());
    save_state_inner(&app, &state)?;
    Ok(state)
}

#[tauri::command]
async fn start_microsoft_login(app: AppHandle, client_id: Option<String>) -> Result<BrowserLoginResult, String> {
    let mut state = load_state_inner(&app)?;
    if let Some(client_id) = client_id.map(|value| value.trim().to_string()).filter(|value| !value.is_empty()) {
        state.settings.client_id = client_id;
        save_state_inner(&app, &state)?;
    }

    let client_id = state.settings.client_id.trim().to_string();
    if client_id.is_empty() {
        return Err(
            "Microsoft Client ID fehlt. Das ist die Application/Client ID aus einer Azure App-Registrierung."
                .to_string(),
        );
    }

    let redirect_uri = normalize_redirect_uri(&state.settings.redirect_uri);
    state.settings.redirect_uri = redirect_uri.clone();
    save_state_inner(&app, &state)?;

    let login = auth::begin_browser_login(&client_id, &redirect_uri)?;
    let listener = create_login_listener(&redirect_uri)?;
    open_url(&login.authorize_url);

    let expected_state = login.state.clone();
    let mut callback = tauri::async_runtime::spawn_blocking(move || wait_for_login_callback(listener, &expected_state))
        .await
        .map_err(|err| format!("Login-Callback Thread fehlgeschlagen: {err}"))??;

    let account = match auth::exchange_auth_code(&client_id, &redirect_uri, &callback.code, &login.code_verifier).await {
        Ok(account) => account,
        Err(err) => {
            respond_to_browser(&mut callback.stream, false, &err);
            return Err(err);
        }
    };
    let expires_at = unix_now() + account.expires_in.saturating_sub(60);
    let account_id = upsert_authenticated_account(&mut state, account, expires_at);
    state.logs.push("Microsoft Login erfolgreich.".to_string());
    save_state_inner(&app, &state)?;
    respond_to_browser(
        &mut callback.stream,
        true,
        "Anmeldung erfolgreich. Du kannst diesen Tab schliessen und zum Launcher zurueckkehren.",
    );

    Ok(BrowserLoginResult {
        message: "Microsoft Login erfolgreich.".to_string(),
        account_id,
        state,
    })
}

#[tauri::command]
async fn launch_profile(app: AppHandle, profile_id: String, account_id: Option<String>) -> Result<LauncherState, String> {
    let mut state = load_state_inner(&app)?;
    let profile = state
        .profiles
        .iter()
        .find(|item| item.id == profile_id)
        .cloned()
        .ok_or_else(|| "Profil nicht gefunden.".to_string())?;
    let account = prepare_launch_account(&app, &mut state, account_id).await?;

    state.logs.push(format!(
        "Starte Minecraft: {} / {} / {} MB / {}",
        profile.name, profile.version, profile.memory, account.name
    ));
    save_state_inner(&app, &state)?;

    let minecraft_dir = minecraft_dir(&app, &state)?;
    let java_path = state.settings.java_path.clone();
    let launch_profile = minecraft::LaunchProfile {
        loader: profile.loader.clone(),
        version: profile.version.clone(),
        loader_version: profile.loader_version.clone(),
        memory: profile.memory,
        server: profile.server.clone(),
    };
    minecraft::launch_minecraft(minecraft_dir, java_path, launch_profile, account).await?;

    state.logs.push(format!("Minecraft Prozess gestartet: {}", profile.name));
    save_state_inner(&app, &state)?;
    Ok(state)
}

#[tauri::command]
fn load_quickplay_servers() -> Result<Vec<ServerEntry>, String> {
    let Some(path) = minecraft_servers_path() else {
        return Ok(vec![]);
    };

    let bytes = fs::read(&path).map_err(|err| format!("servers.dat konnte nicht gelesen werden: {err}"))?;
    parse_servers_dat(&bytes).map(|servers| servers.into_iter().take(5).collect())
}

#[tauri::command]
async fn load_version_options(game_version: Option<String>) -> Result<minecraft::VersionOptions, String> {
    minecraft::load_version_options(game_version).await
}

#[tauri::command]
fn minimize_window(window: tauri::Window) -> Result<(), String> {
    window.minimize().map_err(|err| format!("Fenster konnte nicht minimiert werden: {err}"))
}

#[tauri::command]
fn toggle_window_maximize(window: tauri::Window) -> Result<(), String> {
    let is_maximized = window
        .is_maximized()
        .map_err(|err| format!("Fensterstatus konnte nicht gelesen werden: {err}"))?;

    if is_maximized {
        window
            .unmaximize()
            .map_err(|err| format!("Fenster konnte nicht verkleinert werden: {err}"))
    } else {
        window
            .maximize()
            .map_err(|err| format!("Fenster konnte nicht maximiert werden: {err}"))
    }
}

#[tauri::command]
fn close_window(window: tauri::Window) -> Result<(), String> {
    window.close().map_err(|err| format!("Fenster konnte nicht geschlossen werden: {err}"))
}

#[tauri::command]
fn start_window_drag(window: tauri::Window) -> Result<(), String> {
    window
        .start_dragging()
        .map_err(|err| format!("Fenster konnte nicht verschoben werden: {err}"))
}

fn minecraft_servers_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    let path = PathBuf::from(appdata).join(".minecraft").join("servers.dat");
    path.exists().then_some(path)
}

const TAG_END: u8 = 0;
const TAG_BYTE: u8 = 1;
const TAG_SHORT: u8 = 2;
const TAG_INT: u8 = 3;
const TAG_LONG: u8 = 4;
const TAG_FLOAT: u8 = 5;
const TAG_DOUBLE: u8 = 6;
const TAG_BYTE_ARRAY: u8 = 7;
const TAG_STRING: u8 = 8;
const TAG_LIST: u8 = 9;
const TAG_COMPOUND: u8 = 10;
const TAG_INT_ARRAY: u8 = 11;
const TAG_LONG_ARRAY: u8 = 12;

fn parse_servers_dat(bytes: &[u8]) -> Result<Vec<ServerEntry>, String> {
    let mut decoded = Vec::new();
    let data = match GzDecoder::new(bytes).read_to_end(&mut decoded) {
        Ok(_) => decoded,
        Err(_) => bytes.to_vec(),
    };

    let mut reader = NbtReader::new(&data);
    let root_type = reader.read_u8()?;
    if root_type != TAG_COMPOUND {
        return Err("servers.dat hat kein NBT-Compound als Root.".to_string());
    }

    let _root_name = reader.read_string()?;
    read_root_compound(&mut reader)
}

fn read_root_compound(reader: &mut NbtReader<'_>) -> Result<Vec<ServerEntry>, String> {
    let mut servers = Vec::new();

    loop {
        let tag = reader.read_u8()?;
        if tag == TAG_END {
            break;
        }

        let name = reader.read_string()?;
        if tag == TAG_LIST && name == "servers" {
            servers = read_servers_list(reader)?;
        } else {
            reader.skip_payload(tag)?;
        }
    }

    Ok(servers)
}

fn read_servers_list(reader: &mut NbtReader<'_>) -> Result<Vec<ServerEntry>, String> {
    let item_type = reader.read_u8()?;
    let len = reader.read_len()?;
    if item_type != TAG_COMPOUND {
        for _ in 0..len {
            reader.skip_payload(item_type)?;
        }
        return Ok(vec![]);
    }

    let mut servers = Vec::new();
    for _ in 0..len {
        let server = read_server_compound(reader)?;
        if !server.ip.trim().is_empty() {
            servers.push(server);
        }
    }

    Ok(servers)
}

fn read_server_compound(reader: &mut NbtReader<'_>) -> Result<ServerEntry, String> {
    let mut server = ServerEntry {
        name: String::new(),
        ip: String::new(),
    };

    loop {
        let tag = reader.read_u8()?;
        if tag == TAG_END {
            break;
        }

        let field_name = reader.read_string()?;
        if tag == TAG_STRING {
            let value = reader.read_string()?;
            match field_name.as_str() {
                "name" => server.name = value,
                "ip" => server.ip = value,
                _ => {}
            }
        } else {
            reader.skip_payload(tag)?;
        }
    }

    if server.name.trim().is_empty() {
        server.name = server.ip.clone();
    }

    Ok(server)
}

struct NbtReader<'a> {
    data: &'a [u8],
    cursor: usize,
}

impl<'a> NbtReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, cursor: 0 }
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn read_u16(&mut self) -> Result<u16, String> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn read_i32(&mut self) -> Result<i32, String> {
        let bytes = self.take(4)?;
        Ok(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_len(&mut self) -> Result<usize, String> {
        let len = self.read_i32()?;
        if len < 0 {
            return Err("NBT-Laenge ist negativ.".to_string());
        }
        Ok(len as usize)
    }

    fn read_string(&mut self) -> Result<String, String> {
        let len = self.read_u16()? as usize;
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|err| format!("NBT-String ist kein UTF-8: {err}"))
    }

    fn skip_payload(&mut self, tag: u8) -> Result<(), String> {
        match tag {
            TAG_END => Ok(()),
            TAG_BYTE => self.skip(1),
            TAG_SHORT => self.skip(2),
            TAG_INT | TAG_FLOAT => self.skip(4),
            TAG_LONG | TAG_DOUBLE => self.skip(8),
            TAG_BYTE_ARRAY => {
                let len = self.read_len()?;
                self.skip(len)
            }
            TAG_STRING => self.read_string().map(|_| ()),
            TAG_LIST => {
                let item_type = self.read_u8()?;
                let len = self.read_len()?;
                for _ in 0..len {
                    self.skip_payload(item_type)?;
                }
                Ok(())
            }
            TAG_COMPOUND => {
                loop {
                    let child_tag = self.read_u8()?;
                    if child_tag == TAG_END {
                        break;
                    }
                    let _name = self.read_string()?;
                    self.skip_payload(child_tag)?;
                }
                Ok(())
            }
            TAG_INT_ARRAY => {
                let len = self.read_len()?;
                self.skip(len.checked_mul(4).ok_or_else(|| "NBT IntArray ist zu gross.".to_string())?)
            }
            TAG_LONG_ARRAY => {
                let len = self.read_len()?;
                self.skip(len.checked_mul(8).ok_or_else(|| "NBT LongArray ist zu gross.".to_string())?)
            }
            _ => Err(format!("Unbekannter NBT-Tag: {tag}")),
        }
    }

    fn skip(&mut self, len: usize) -> Result<(), String> {
        self.take(len).map(|_| ())
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self
            .cursor
            .checked_add(len)
            .ok_or_else(|| "NBT-Cursor overflow.".to_string())?;
        if end > self.data.len() {
            return Err("servers.dat endet unerwartet.".to_string());
        }
        let bytes = &self.data[self.cursor..end];
        self.cursor = end;
        Ok(bytes)
    }
}

fn upsert_authenticated_account(
    state: &mut LauncherState,
    account: auth::AuthenticatedAccount,
    expires_at: u64,
) -> String {
    if let Some(existing) = state
        .accounts
        .iter_mut()
        .find(|item| item.uuid.as_deref() == Some(account.uuid.as_str()) || item.name.eq_ignore_ascii_case(&account.name))
    {
        existing.name = account.name;
        existing.kind = "Microsoft".to_string();
        existing.uuid = Some(account.uuid);
        existing.access_token = Some(account.minecraft_access_token);
        existing.refresh_token = account.microsoft_refresh_token;
        existing.expires_at = Some(expires_at);
        return existing.id.clone();
    }

    let id = Uuid::new_v4().to_string();
    state.accounts.push(Account {
        id: id.clone(),
        name: account.name,
        kind: "Microsoft".to_string(),
        added_at: chrono_like_now(),
        uuid: Some(account.uuid),
        access_token: Some(account.minecraft_access_token),
        refresh_token: account.microsoft_refresh_token,
        expires_at: Some(expires_at),
    });
    id
}

async fn prepare_launch_account(
    app: &AppHandle,
    state: &mut LauncherState,
    account_id: Option<String>,
) -> Result<minecraft::LaunchAccount, String> {
    let selected_id = account_id.filter(|id| !id.trim().is_empty());
    let Some(selected_id) = selected_id else {
        return Ok(offline_account("Steve", "00000000000000000000000000000000"));
    };

    let index = state
        .accounts
        .iter()
        .position(|account| account.id == selected_id)
        .ok_or_else(|| "Account nicht gefunden.".to_string())?;

    let needs_refresh = state.accounts[index].kind == "Microsoft"
        && state.accounts[index]
            .expires_at
            .map(|expires_at| expires_at <= unix_now())
            .unwrap_or(true)
        && state.accounts[index].refresh_token.is_some();

    if needs_refresh {
        let client_id = state.settings.client_id.trim();
        if client_id.is_empty() {
            return Err("Microsoft Token ist abgelaufen und Client ID fehlt.".to_string());
        }
        let refresh_token = state.accounts[index]
            .refresh_token
            .clone()
            .ok_or_else(|| "Refresh Token fehlt.".to_string())?;
        let refreshed = auth::refresh_login(client_id, &refresh_token).await?;
        let expires_at = unix_now() + refreshed.expires_in.saturating_sub(60);
        state.accounts[index].name = refreshed.name;
        state.accounts[index].uuid = Some(refreshed.uuid);
        state.accounts[index].access_token = Some(refreshed.minecraft_access_token);
        state.accounts[index].refresh_token = refreshed.microsoft_refresh_token;
        state.accounts[index].expires_at = Some(expires_at);
        save_state_inner(app, state)?;
    }

    let account = &state.accounts[index];
    if account.kind == "Microsoft" {
        let Some(uuid) = account.uuid.clone() else {
            return Ok(offline_account(&account.name, &account.id.replace('-', "")));
        };
        let Some(access_token) = account.access_token.clone() else {
            return Ok(offline_account(&account.name, &account.id.replace('-', "")));
        };
        return Ok(minecraft::LaunchAccount {
            name: account.name.clone(),
            uuid,
            access_token,
            user_type: "msa".to_string(),
        });
    }

    Ok(offline_account(&account.name, &account.id.replace('-', "")))
}

fn offline_account(name: &str, uuid: &str) -> minecraft::LaunchAccount {
    minecraft::LaunchAccount {
        name: name.to_string(),
        uuid: uuid.chars().filter(|value| value.is_ascii_hexdigit()).take(32).collect(),
        access_token: "0".to_string(),
        user_type: "legacy".to_string(),
    }
}

fn minecraft_dir(app: &AppHandle, state: &LauncherState) -> Result<PathBuf, String> {
    let configured = state.settings.minecraft_dir.trim();
    if configured.is_empty() || configured.starts_with('.') {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|err| format!("AppData konnte nicht ermittelt werden: {err}"))?
            .join("minecraft");
        return Ok(dir);
    }

    let path = PathBuf::from(configured);
    if path.is_absolute() {
        Ok(path)
    } else {
        app.path()
            .app_data_dir()
            .map(|dir| dir.join(path))
            .map_err(|err| format!("AppData konnte nicht ermittelt werden: {err}"))
    }
}

fn open_url(url: &str) {
    let _ = Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
}

struct LoginCallback {
    code: String,
    stream: TcpStream,
}

fn normalize_redirect_uri(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        "http://localhost:53643/callback".to_string()
    } else {
        trimmed.to_string()
    }
}

fn create_login_listener(redirect_uri: &str) -> Result<TcpListener, String> {
    let url = url::Url::parse(redirect_uri).map_err(|err| format!("Redirect URI ist ungueltig: {err}"))?;
    let host = url
        .host_str()
        .ok_or_else(|| "Redirect URI braucht einen Host.".to_string())?;
    let port = url.port().ok_or_else(|| "Redirect URI braucht einen Port.".to_string())?;
    let bind_host = if host == "localhost" { "127.0.0.1" } else { host };
    let listener = TcpListener::bind((bind_host, port))
        .map_err(|err| format!("Login Hook konnte nicht gestartet werden ({bind_host}:{port}): {err}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|err| format!("Login Hook konnte nicht vorbereitet werden: {err}"))?;
    Ok(listener)
}

fn wait_for_login_callback(listener: TcpListener, expected_state: &str) -> Result<LoginCallback, String> {
    let deadline = Instant::now() + Duration::from_secs(180);

    while Instant::now() < deadline {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let mut buffer = [0_u8; 8192];
                let len = stream
                    .read(&mut buffer)
                    .map_err(|err| format!("Login Callback konnte nicht gelesen werden: {err}"))?;
                let request = String::from_utf8_lossy(&buffer[..len]);
                let first_line = request.lines().next().unwrap_or_default();
                let Some(path) = first_line.split_whitespace().nth(1) else {
                    respond_to_browser(&mut stream, false, "Microsoft Callback war ungueltig.");
                    return Err("Microsoft Callback war ungueltig.".to_string());
                };

                let callback_url = format!("http://localhost{path}");
                let url = url::Url::parse(&callback_url)
                    .map_err(|err| format!("Microsoft Callback URL war ungueltig: {err}"))?;
                let params: std::collections::HashMap<String, String> = url.query_pairs().into_owned().collect();

                if let Some(error) = params.get("error") {
                    let description = params.get("error_description").map(String::as_str).unwrap_or(error);
                    respond_to_browser(&mut stream, false, description);
                    return Err(description.to_string());
                }

                if params.get("state").map(String::as_str) != Some(expected_state) {
                    respond_to_browser(&mut stream, false, "Microsoft Login State passt nicht.");
                    return Err("Microsoft Login State passt nicht.".to_string());
                }

                let code = params
                    .get("code")
                    .cloned()
                    .ok_or_else(|| "Microsoft Callback enthielt keinen Code.".to_string())?;
                return Ok(LoginCallback { code, stream });
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(err) => return Err(format!("Login Hook Fehler: {err}")),
        }
    }

    Err("Microsoft Login wurde nicht rechtzeitig abgeschlossen.".to_string())
}

fn respond_to_browser(stream: &mut TcpStream, success: bool, message: &str) {
    let title = if success {
        "Anmeldung erfolgreich!"
    } else {
        "Anmeldung fehlgeschlagen"
    };
    let color = if success { "#22c55e" } else { "#ef4444" };
    let escaped = escape_html(message);
    let body = format!(
        r#"<!doctype html>
<html lang="de">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{title}</title>
  <style>
    body {{ margin: 0; height: 100vh; display: grid; place-items: center; background: #0b0f14; color: #f8fafc; font-family: Segoe UI, Arial, sans-serif; }}
    main {{ width: min(420px, calc(100vw - 32px)); padding: 34px; border-radius: 16px; background: #171b22; border: 1px solid #2d3440; text-align: center; box-shadow: 0 24px 70px rgba(0,0,0,.45); }}
    .icon {{ width: 58px; height: 58px; border-radius: 999px; display: grid; place-items: center; margin: 0 auto 18px; color: {color}; background: rgba(255,255,255,.06); border: 1px solid {color}; font-size: 20px; font-weight: 900; }}
    h1 {{ margin: 0 0 10px; font-size: 22px; }}
    p {{ margin: 0; color: #a8b0bd; line-height: 1.5; }}
  </style>
</head>
<body>
  <main>
    <div class="icon">{}</div>
    <h1>{title}</h1>
    <p>{escaped}</p>
  </main>
</body>
</html>"#,
        if success { "OK" } else { "!" }
    );
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn chrono_like_now() -> String {
    format!("{}", unix_now())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            load_state,
            save_profile,
            save_settings,
            create_profile,
            delete_profile,
            remove_account,
            start_microsoft_login,
            launch_profile,
            load_quickplay_servers,
            load_version_options,
            minimize_window,
            toggle_window_maximize,
            close_window,
            start_window_drag
        ])
        .run(tauri::generate_context!())
        .expect("error while running SonarClient");
}
