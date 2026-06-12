use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    fs::File,
    io,
    path::{Path, PathBuf},
    process::Command,
};
use zip::ZipArchive;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const VERSION_MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const RESOURCES_URL: &str = "https://resources.download.minecraft.net";
const FABRIC_META_URL: &str = "https://meta.fabricmc.net/v2/versions/loader";
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone)]
pub struct LaunchProfile {
    pub loader: String,
    pub version: String,
    pub loader_version: String,
    pub memory: u16,
    pub server: String,
}

#[derive(Debug, Clone)]
pub struct LaunchAccount {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub user_type: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionOptions {
    minecraft_versions: Vec<String>,
    fabric_loader_versions: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct VersionManifest {
    latest: LatestVersions,
    versions: Vec<VersionSummary>,
}

#[derive(Debug, Deserialize)]
struct LatestVersions {
    release: String,
    snapshot: String,
}

#[derive(Debug, Deserialize)]
struct VersionSummary {
    id: String,
    url: String,
    #[serde(rename = "type")]
    version_type: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionFile {
    id: String,
    #[serde(default)]
    assets: String,
    #[serde(rename = "type", default)]
    version_type: String,
    #[serde(default)]
    main_class: String,
    #[serde(default)]
    minecraft_arguments: Option<String>,
    #[serde(default)]
    arguments: Option<VersionArguments>,
    #[serde(default)]
    downloads: Option<VersionDownloads>,
    #[serde(default)]
    asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    libraries: Vec<Library>,
    #[serde(skip)]
    custom_jvm_args: Vec<String>,
    #[serde(skip)]
    client_jar_id: String,
}

#[derive(Debug, Deserialize)]
struct VersionArguments {
    #[serde(default)]
    game: Vec<Argument>,
    #[serde(default)]
    jvm: Vec<Argument>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Argument {
    Text(String),
    Object {
        #[serde(default)]
        rules: Option<Vec<Rule>>,
        value: ArgumentValue,
    },
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ArgumentValue {
    Text(String),
    List(Vec<String>),
}

#[derive(Debug, Deserialize)]
struct VersionDownloads {
    client: DownloadInfo,
}

#[derive(Debug, Deserialize, Clone)]
struct DownloadInfo {
    #[serde(default)]
    path: Option<String>,
    url: String,
}

#[derive(Debug, Deserialize)]
struct AssetIndexRef {
    id: String,
    url: String,
}

#[derive(Debug, Deserialize)]
struct AssetIndex {
    objects: HashMap<String, AssetObject>,
}

#[derive(Debug, Deserialize)]
struct AssetObject {
    hash: String,
}

#[derive(Debug, Deserialize)]
struct Library {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    rules: Option<Vec<Rule>>,
    downloads: Option<LibraryDownloads>,
    #[serde(default)]
    natives: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct LibraryDownloads {
    artifact: Option<DownloadInfo>,
    #[serde(default)]
    classifiers: HashMap<String, DownloadInfo>,
}

#[derive(Debug, Deserialize)]
struct Rule {
    action: String,
    #[serde(default)]
    os: Option<RuleOs>,
    #[serde(default)]
    features: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct RuleOs {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderEntry {
    loader: FabricLoaderInfo,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderInfo {
    version: String,
    #[serde(default)]
    stable: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FabricProfile {
    id: String,
    main_class: String,
    #[serde(default)]
    arguments: Option<VersionArguments>,
    #[serde(default)]
    libraries: Vec<Library>,
}

pub async fn launch_minecraft(
    root_dir: PathBuf,
    java_path: String,
    profile: LaunchProfile,
    account: LaunchAccount,
) -> Result<(), String> {
    let client = Client::new();
    let mut version = prepare_version(&client, &root_dir, &profile.version).await?;
    if profile.loader.eq_ignore_ascii_case("fabric") {
        apply_fabric_profile(&client, &mut version, &profile).await?;
    }
    let natives_dir = root_dir.join("natives").join(&version.id);
    if natives_dir.exists() {
        fs::remove_dir_all(&natives_dir).map_err(|err| format!("Natives konnten nicht bereinigt werden: {err}"))?;
    }
    fs::create_dir_all(&natives_dir).map_err(|err| format!("Natives Ordner konnte nicht erstellt werden: {err}"))?;

    let classpath = prepare_libraries(&client, &root_dir, &version, &natives_dir).await?;
    prepare_assets(&client, &root_dir, &version).await?;

    let game_dir = root_dir.join("game");
    fs::create_dir_all(&game_dir).map_err(|err| format!("Game-Ordner konnte nicht erstellt werden: {err}"))?;

    let args = build_launch_args(&root_dir, &game_dir, &natives_dir, &classpath, &version, &profile, &account);
    let java = if java_path.trim().is_empty() {
        "java".to_string()
    } else {
        java_path
    };

    let mut command = Command::new(java);
    command.args(args).current_dir(&game_dir);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command
        .spawn()
        .map_err(|err| format!("Java/Minecraft konnte nicht gestartet werden: {err}"))?;

    Ok(())
}

pub async fn load_version_options(game_version: Option<String>) -> Result<VersionOptions, String> {
    let client = Client::new();
    let manifest: VersionManifest = client
        .get(VERSION_MANIFEST_URL)
        .send()
        .await
        .map_err(|err| format!("Versionsmanifest konnte nicht geladen werden: {err}"))?
        .error_for_status()
        .map_err(|err| format!("Versionsmanifest HTTP Fehler: {err}"))?
        .json()
        .await
        .map_err(|err| format!("Versionsmanifest war ungueltig: {err}"))?;

    let requested = game_version.as_deref().unwrap_or("latest-release");
    let resolved_game_version = resolve_manifest_version(&manifest, requested);
    let fabric_loader_versions = load_fabric_loader_versions(&client, &resolved_game_version)
        .await
        .unwrap_or_else(|_| vec!["latest".to_string()]);

    Ok(VersionOptions {
        minecraft_versions: collect_minecraft_versions(&manifest),
        fabric_loader_versions,
    })
}

async fn prepare_version(client: &Client, root_dir: &Path, requested_version: &str) -> Result<VersionFile, String> {
    fs::create_dir_all(root_dir).map_err(|err| format!("Minecraft Ordner konnte nicht erstellt werden: {err}"))?;

    let manifest: VersionManifest = client
        .get(VERSION_MANIFEST_URL)
        .send()
        .await
        .map_err(|err| format!("Versionsmanifest konnte nicht geladen werden: {err}"))?
        .error_for_status()
        .map_err(|err| format!("Versionsmanifest HTTP Fehler: {err}"))?
        .json()
        .await
        .map_err(|err| format!("Versionsmanifest war ungueltig: {err}"))?;

    let version_id = match requested_version {
        "latest-release" | "" => manifest.latest.release,
        "latest-snapshot" => manifest.latest.snapshot,
        other => other.to_string(),
    };

    let summary = manifest
        .versions
        .iter()
        .find(|version| version.id == version_id)
        .ok_or_else(|| format!("Minecraft Version nicht gefunden: {version_id}"))?;

    let version_dir = root_dir.join("versions").join(&summary.id);
    fs::create_dir_all(&version_dir).map_err(|err| format!("Versionsordner konnte nicht erstellt werden: {err}"))?;
    let version_json_path = version_dir.join(format!("{}.json", summary.id));
    download_to(client, &summary.url, &version_json_path).await?;

    let raw = fs::read_to_string(&version_json_path).map_err(|err| format!("Version JSON konnte nicht gelesen werden: {err}"))?;
    let mut version: VersionFile =
        serde_json::from_str(&raw).map_err(|err| format!("Version JSON war ungueltig: {err}"))?;
    version.client_jar_id = version.id.clone();

    let downloads = version
        .downloads
        .as_ref()
        .ok_or_else(|| format!("Version hat keinen Client-Download: {}", version.id))?;
    let client_jar = version_dir.join(format!("{}.jar", version.id));
    download_to(client, &downloads.client.url, &client_jar).await?;

    Ok(version)
}

fn collect_minecraft_versions(manifest: &VersionManifest) -> Vec<String> {
    let mut versions = vec!["latest-release".to_string(), "latest-snapshot".to_string()];

    for version in manifest
        .versions
        .iter()
        .filter(|version| version.version_type == "release")
    {
        if !versions.contains(&version.id) {
            versions.push(version.id.clone());
        }
    }

    versions
}

fn resolve_manifest_version(manifest: &VersionManifest, requested_version: &str) -> String {
    match requested_version.trim() {
        "" | "latest" | "latest-release" => manifest.latest.release.clone(),
        "latest-snapshot" => manifest.latest.snapshot.clone(),
        other => other.to_string(),
    }
}

async fn load_fabric_loader_versions(
    client: &Client,
    game_version: &str,
) -> Result<Vec<String>, String> {
    let url = format!("{FABRIC_META_URL}/{game_version}");
    let versions: Vec<FabricLoaderEntry> = client
        .get(&url)
        .send()
        .await
        .map_err(|err| format!("Fabric Loaderliste konnte nicht geladen werden: {err}"))?
        .error_for_status()
        .map_err(|err| format!("Fabric Loaderliste HTTP Fehler: {err}"))?
        .json()
        .await
        .map_err(|err| format!("Fabric Loaderliste war ungueltig: {err}"))?;

    let mut loader_versions = vec!["latest".to_string()];
    for version in versions {
        if !loader_versions.contains(&version.loader.version) {
            loader_versions.push(version.loader.version);
        }
    }

    Ok(loader_versions)
}

async fn apply_fabric_profile(client: &Client, version: &mut VersionFile, profile: &LaunchProfile) -> Result<(), String> {
    let loader_version = resolve_fabric_loader_version(client, &version.id, &profile.loader_version).await?;
    let url = format!("{FABRIC_META_URL}/{}/{}/profile/json", version.id, loader_version);
    let fabric: FabricProfile = client
        .get(&url)
        .send()
        .await
        .map_err(|err| format!("Fabric Profil konnte nicht geladen werden: {err}"))?
        .error_for_status()
        .map_err(|err| format!("Fabric Profil HTTP Fehler: {err}"))?
        .json()
        .await
        .map_err(|err| format!("Fabric Profil war ungueltig: {err}"))?;

    version.id = fabric.id;
    version.main_class = fabric.main_class;
    version.libraries.extend(fabric.libraries);
    if let Some(arguments) = fabric.arguments {
        version.custom_jvm_args = collect_raw_arguments(&arguments.jvm);
    }

    Ok(())
}

async fn resolve_fabric_loader_version(client: &Client, game_version: &str, loader_version: &str) -> Result<String, String> {
    let requested = loader_version.trim();
    if !requested.is_empty() && requested != "latest" {
        return Ok(requested.to_string());
    }

    let url = format!("{FABRIC_META_URL}/{game_version}");
    let versions: Vec<FabricLoaderEntry> = client
        .get(&url)
        .send()
        .await
        .map_err(|err| format!("Fabric Loaderliste konnte nicht geladen werden: {err}"))?
        .error_for_status()
        .map_err(|err| format!("Fabric Loaderliste HTTP Fehler: {err}"))?
        .json()
        .await
        .map_err(|err| format!("Fabric Loaderliste war ungueltig: {err}"))?;

    versions
        .iter()
        .find(|item| item.loader.stable)
        .or_else(|| versions.first())
        .map(|item| item.loader.version.clone())
        .ok_or_else(|| format!("Kein Fabric Loader fuer {game_version} gefunden."))
}

async fn prepare_libraries(
    client: &Client,
    root_dir: &Path,
    version: &VersionFile,
    natives_dir: &Path,
) -> Result<String, String> {
    let libraries_dir = root_dir.join("libraries");
    let mut classpath = Vec::new();

    for library in &version.libraries {
        if !rules_allow(&library.rules) {
            continue;
        }

        if let Some(downloads) = &library.downloads {
            if let Some(artifact) = &downloads.artifact {
                let path = download_path(&libraries_dir, artifact)?;
                download_to(client, &artifact.url, &path).await?;
                classpath.push(path);
            }

            if let Some(classifier_template) = library.natives.get("windows") {
                let classifier = classifier_template.replace("${arch}", "64");
                if let Some(native_download) = downloads.classifiers.get(&classifier) {
                    let path = download_path(&libraries_dir, native_download)?;
                    download_to(client, &native_download.url, &path).await?;
                    extract_native_zip(&path, natives_dir)?;
                }
            }
        } else if let (Some(name), Some(base_url)) = (&library.name, &library.url) {
            let (url, path) = maven_download(base_url, name)?;
            let full_path = libraries_dir.join(path);
            download_to(client, &url, &full_path).await?;
            classpath.push(full_path);
        }
    }

    let client_jar = root_dir
        .join("versions")
        .join(&version.client_jar_id)
        .join(format!("{}.jar", version.client_jar_id));
    classpath.push(client_jar);

    let separator = if cfg!(windows) { ";" } else { ":" };
    Ok(classpath
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(separator))
}

async fn prepare_assets(client: &Client, root_dir: &Path, version: &VersionFile) -> Result<(), String> {
    let Some(asset_index) = &version.asset_index else {
        return Ok(());
    };

    let indexes_dir = root_dir.join("assets").join("indexes");
    let index_path = indexes_dir.join(format!("{}.json", asset_index.id));
    download_to(client, &asset_index.url, &index_path).await?;

    let raw = fs::read_to_string(&index_path).map_err(|err| format!("Asset-Index konnte nicht gelesen werden: {err}"))?;
    let index: AssetIndex = serde_json::from_str(&raw).map_err(|err| format!("Asset-Index war ungueltig: {err}"))?;

    for object in index.objects.values() {
        let prefix = object
            .hash
            .get(0..2)
            .ok_or_else(|| format!("Asset Hash ist ungueltig: {}", object.hash))?;
        let path = root_dir.join("assets").join("objects").join(prefix).join(&object.hash);
        if path.exists() {
            continue;
        }
        let url = format!("{RESOURCES_URL}/{prefix}/{}", object.hash);
        download_to(client, &url, &path).await?;
    }

    Ok(())
}

fn build_launch_args(
    root_dir: &Path,
    game_dir: &Path,
    natives_dir: &Path,
    classpath: &str,
    version: &VersionFile,
    profile: &LaunchProfile,
    account: &LaunchAccount,
) -> Vec<String> {
    let assets_root = root_dir.join("assets");
    let assets_index_name = version.assets.clone();
    let mut replacements = HashMap::new();
    replacements.insert("auth_player_name", account.name.clone());
    replacements.insert("version_name", version.id.clone());
    replacements.insert("game_directory", game_dir.to_string_lossy().to_string());
    replacements.insert("assets_root", assets_root.to_string_lossy().to_string());
    replacements.insert("assets_index_name", assets_index_name);
    replacements.insert("auth_uuid", account.uuid.clone());
    replacements.insert("auth_access_token", account.access_token.clone());
    replacements.insert("clientid", "SonarClient".to_string());
    replacements.insert("auth_xuid", String::new());
    replacements.insert("user_type", account.user_type.clone());
    replacements.insert("version_type", version.version_type.clone());

    let mut args = vec![
        format!("-Xmx{}M", profile.memory),
        "-Dfile.encoding=UTF-8".to_string(),
        format!("-Djava.library.path={}", natives_dir.to_string_lossy()),
        format!("-Djna.tmpdir={}", natives_dir.to_string_lossy()),
        format!("-Dorg.lwjgl.system.SharedLibraryExtractPath={}", natives_dir.to_string_lossy()),
        format!("-Dio.netty.native.workdir={}", natives_dir.to_string_lossy()),
        "-Dminecraft.launcher.brand=SonarClient".to_string(),
        "-Dminecraft.launcher.version=0.1.0".to_string(),
    ];
    args.extend(version.custom_jvm_args.iter().map(|arg| replace_placeholders(arg, &replacements)));
    args.extend(["-cp".to_string(), classpath.to_string(), version.main_class.clone()]);

    if let Some(arguments) = &version.arguments {
        args.extend(collect_game_arguments(arguments, &replacements));
    } else if let Some(minecraft_arguments) = &version.minecraft_arguments {
        args.extend(
            minecraft_arguments
                .split_whitespace()
                .map(|arg| replace_placeholders(arg, &replacements)),
        );
    }

    if !profile.server.trim().is_empty() {
        let mut parts = profile.server.splitn(2, ':');
        if let Some(host) = parts.next() {
            args.push("--server".to_string());
            args.push(host.to_string());
        }
        if let Some(port) = parts.next() {
            args.push("--port".to_string());
            args.push(port.to_string());
        }
    }

    args
}

fn collect_game_arguments(arguments: &VersionArguments, replacements: &HashMap<&str, String>) -> Vec<String> {
    let mut result = Vec::new();

    for argument in &arguments.game {
        match argument {
            Argument::Text(value) => result.push(replace_placeholders(value, replacements)),
            Argument::Object { rules, value } => {
                if !rules_allow(rules) {
                    continue;
                }
                match value {
                    ArgumentValue::Text(text) => result.push(replace_placeholders(text, replacements)),
                    ArgumentValue::List(items) => {
                        result.extend(items.iter().map(|item| replace_placeholders(item, replacements)));
                    }
                }
            }
        }
    }

    result
}

fn collect_raw_arguments(arguments: &[Argument]) -> Vec<String> {
    let replacements = HashMap::new();
    let mut result = Vec::new();

    for argument in arguments {
        match argument {
            Argument::Text(value) => result.push(value.clone()),
            Argument::Object { rules, value } => {
                if !rules_allow(rules) {
                    continue;
                }
                match value {
                    ArgumentValue::Text(text) => result.push(replace_placeholders(text, &replacements)),
                    ArgumentValue::List(items) => result.extend(items.iter().map(|item| replace_placeholders(item, &replacements))),
                }
            }
        }
    }

    result
}

fn replace_placeholders(input: &str, replacements: &HashMap<&str, String>) -> String {
    let mut output = input.to_string();
    for (key, value) in replacements {
        output = output.replace(&format!("${{{key}}}"), value);
    }
    output
}

fn rules_allow(rules: &Option<Vec<Rule>>) -> bool {
    let Some(rules) = rules else {
        return true;
    };

    let mut allowed = false;
    for rule in rules {
        if rule_applies(rule) {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

fn rule_applies(rule: &Rule) -> bool {
    if rule.features.is_some() {
        return false;
    }

    if let Some(os) = &rule.os {
        if let Some(name) = &os.name {
            return name == current_os_name();
        }
    }

    true
}

fn current_os_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

fn download_path(root: &Path, download: &DownloadInfo) -> Result<PathBuf, String> {
    let relative = download
        .path
        .as_deref()
        .ok_or_else(|| format!("Download ohne Pfad: {}", download.url))?;
    Ok(root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR)))
}

fn maven_download(base_url: &str, name: &str) -> Result<(String, PathBuf), String> {
    let parts: Vec<&str> = name.split(':').collect();
    if parts.len() < 3 {
        return Err(format!("Maven-Koordinate ist ungueltig: {name}"));
    }

    let group_path = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let classifier = parts.get(3).copied();
    let file_name = match classifier {
        Some(classifier) => format!("{artifact}-{version}-{classifier}.jar"),
        None => format!("{artifact}-{version}.jar"),
    };
    let relative = format!("{group_path}/{artifact}/{version}/{file_name}");
    let base = base_url.trim_end_matches('/');
    Ok((format!("{base}/{relative}"), PathBuf::from(relative.replace('/', std::path::MAIN_SEPARATOR_STR))))
}

async fn download_to(client: &Client, url: &str, path: &Path) -> Result<(), String> {
    if path.exists() && path.metadata().map(|meta| meta.len() > 0).unwrap_or(false) {
        return Ok(());
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("Ordner konnte nicht erstellt werden: {err}"))?;
    }

    let bytes = client
        .get(url)
        .send()
        .await
        .map_err(|err| format!("Download fehlgeschlagen ({url}): {err}"))?
        .error_for_status()
        .map_err(|err| format!("Download HTTP Fehler ({url}): {err}"))?
        .bytes()
        .await
        .map_err(|err| format!("Download konnte nicht gelesen werden ({url}): {err}"))?;

    fs::write(path, bytes).map_err(|err| format!("Datei konnte nicht geschrieben werden: {err}"))
}

fn extract_native_zip(path: &Path, target_dir: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|err| format!("Native ZIP konnte nicht geoeffnet werden: {err}"))?;
    let mut archive = ZipArchive::new(file).map_err(|err| format!("Native ZIP war ungueltig: {err}"))?;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|err| format!("Native ZIP Eintrag konnte nicht gelesen werden: {err}"))?;
        let name = entry.name().replace('\\', "/");
        if name.starts_with("META-INF/") || name.ends_with('/') {
            continue;
        }

        let Some(enclosed_name) = entry.enclosed_name() else {
            continue;
        };
        let output = target_dir.join(enclosed_name);
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent).map_err(|err| format!("Native Ordner konnte nicht erstellt werden: {err}"))?;
        }

        let mut output_file =
            File::create(&output).map_err(|err| format!("Native Datei konnte nicht erstellt werden: {err}"))?;
        io::copy(&mut entry, &mut output_file).map_err(|err| format!("Native Datei konnte nicht entpackt werden: {err}"))?;
    }

    Ok(())
}
