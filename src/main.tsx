import React, { useEffect, useMemo, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Boxes,
  Gamepad2,
  LogIn,
  Newspaper,
  Play,
  Plus,
  Save,
  Settings,
  Trash2,
  X,
  Minus,
  Square,
} from "lucide-react";
import sonarLogo from "./assets/sonar-logo.png";
import "./styles.css";

const appWindow = getCurrentWindow();
const DEFAULT_MICROSOFT_CLIENT_ID = "9604d2ca-ee80-4c5d-8446-e422fab1a763";
const RAM_PRESETS = [2048, 4096, 6144, 8192];
const VERSION_SHORTCUTS = ["latest-release", "latest-snapshot"];

type Account = {
  id: string;
  name: string;
  kind: string;
  added_at: string;
  uuid?: string | null;
  access_token?: string | null;
  refresh_token?: string | null;
  expires_at?: number | null;
};

type Profile = {
  id: string;
  name: string;
  loader: string;
  version: string;
  loader_version: string;
  memory: number;
  server: string;
};

type ServerEntry = {
  name: string;
  ip: string;
};

type VersionOptions = {
  minecraft_versions: string[];
  fabric_loader_versions: string[];
};

type LauncherSettings = {
  client_id: string;
  redirect_uri: string;
  minecraft_dir: string;
  java_path: string;
};

type MicrosoftLoginResult = {
  message: string;
  account_id: string;
  state: LauncherState;
};

type LauncherState = {
  accounts: Account[];
  profiles: Profile[];
  settings: LauncherSettings;
  logs: string[];
};

type SectionId = "play" | "instances" | "instanceManager" | "log" | "settings";

const emptyState: LauncherState = {
  accounts: [],
  profiles: [],
  settings: {
    client_id: DEFAULT_MICROSOFT_CLIENT_ID,
    redirect_uri: "http://localhost:53643/callback",
    minecraft_dir: ".sonarclient/minecraft",
    java_path: "java",
  },
  logs: [],
};

const fallbackVersionOptions: VersionOptions = {
  minecraft_versions: VERSION_SHORTCUTS,
  fabric_loader_versions: ["latest"],
};

function mergeSelectedOption(options: string[], selected?: string) {
  const value = selected?.trim();
  if (!value || options.includes(value)) return options;
  return [value, ...options];
}

function formatMinecraftVersion(version: string) {
  if (version === "latest-release") return "Latest Release";
  if (version === "latest-snapshot") return "Latest Snapshot";
  return version;
}

function formatFabricLoaderVersion(version: string) {
  return version === "latest" ? "Latest" : version;
}

function App() {
  const [state, setState] = useState<LauncherState>(emptyState);
  const [selectedProfileId, setSelectedProfileId] = useState("");
  const [selectedAccountId, setSelectedAccountId] = useState("");
  const [draft, setDraft] = useState<Profile | null>(null);
  const [settingsDraft, setSettingsDraft] = useState<LauncherSettings>(emptyState.settings);
  const [versionOptions, setVersionOptions] = useState<VersionOptions>(fallbackVersionOptions);
  const [versionOptionsLoading, setVersionOptionsLoading] = useState(false);
  const [quickplay, setQuickplay] = useState<ServerEntry[]>([]);
  const [loginPolling, setLoginPolling] = useState(false);
  const [accountMenuOpen, setAccountMenuOpen] = useState(false);
  const [activeSection, setActiveSection] = useState<SectionId>("play");
  const [instancesPulse, setInstancesPulse] = useState(0);
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);

  const selectedProfile = useMemo(
    () => state.profiles.find((profile) => profile.id === selectedProfileId) ?? state.profiles[0],
    [state.profiles, selectedProfileId],
  );

  const selectedAccount = useMemo(
    () => state.accounts.find((account) => account.id === selectedAccountId),
    [state.accounts, selectedAccountId],
  );

  useEffect(() => {
    invoke<LauncherState>("load_state").then((next) => {
      setState(next);
      setSelectedProfileId(next.profiles[0]?.id ?? "");
      setSelectedAccountId(next.accounts[0]?.id ?? "");
      setDraft(next.profiles[0] ?? null);
      setSettingsDraft(next.settings);
    });

    invoke<ServerEntry[]>("load_quickplay_servers")
      .then((servers) => setQuickplay(servers.slice(0, 5)))
      .catch(() => setQuickplay([]));
  }, []);

  useEffect(() => {
    if (selectedProfile) {
      setDraft({ ...selectedProfile });
    }
  }, [selectedProfile?.id]);

  useEffect(() => {
    const gameVersion = draft?.version || selectedProfile?.version || "latest-release";
    let disposed = false;

    setVersionOptionsLoading(true);
    invoke<VersionOptions>("load_version_options", { gameVersion })
      .then((next) => {
        if (disposed) return;
        setVersionOptions({
          minecraft_versions: mergeSelectedOption(
            next.minecraft_versions.length ? next.minecraft_versions : fallbackVersionOptions.minecraft_versions,
            gameVersion,
          ),
          fabric_loader_versions: next.fabric_loader_versions.length
            ? next.fabric_loader_versions
            : fallbackVersionOptions.fabric_loader_versions,
        });
      })
      .catch(() => {
        if (disposed) return;
        setVersionOptions({
          minecraft_versions: mergeSelectedOption(fallbackVersionOptions.minecraft_versions, gameVersion),
          fabric_loader_versions: fallbackVersionOptions.fabric_loader_versions,
        });
      })
      .finally(() => {
        if (!disposed) setVersionOptionsLoading(false);
      });

    return () => {
      disposed = true;
    };
  }, [draft?.version, selectedProfile?.version]);

  async function run<T>(task: () => Promise<T>) {
    setBusy(true);
    try {
      return await task();
    } finally {
      setBusy(false);
    }
  }

  async function refresh(next: Promise<LauncherState>) {
    const result = await next;
    setState(result);
    if (!result.profiles.some((profile) => profile.id === selectedProfileId)) {
      setSelectedProfileId(result.profiles[0]?.id ?? "");
    }
    if (selectedAccountId && !result.accounts.some((account) => account.id === selectedAccountId)) {
      setSelectedAccountId(result.accounts[0]?.id ?? "");
    }
    return result;
  }

  async function createProfile() {
    const result = await run(() => invoke<LauncherState>("create_profile"));
    const profile = result.profiles[result.profiles.length - 1];
    setState(result);
    setSelectedProfileId(profile?.id ?? "");
    setDraft(profile ?? null);
    setActiveSection(activeSection === "instanceManager" ? "instanceManager" : "instances");
    pulseInstancesPanel();
  }

  async function saveDraft() {
    if (!draft) return;
    await run(() =>
      refresh(invoke<LauncherState>("save_profile", { profile: { ...draft, memory: Number(draft.memory) || 4096 } })),
    );
  }

  async function saveEditor() {
    if (!draft) return;
    await run(async () => {
      await invoke<LauncherState>("save_profile", { profile: { ...draft, memory: Number(draft.memory) || 4096 } });
      return refresh(invoke<LauncherState>("save_settings", { settings: settingsDraft }));
    });
  }

  async function launch() {
    if (!selectedProfile) return;
    await run(() =>
      refresh(invoke<LauncherState>("launch_profile", { profileId: selectedProfile.id, accountId: selectedAccountId || null })),
    );
  }

  function pulseInstancesPanel() {
    setInstancesPulse((value) => value + 1);
  }

  function showInstancesPanel() {
    setActiveSection("instances");
    setAccountMenuOpen(false);
    pulseInstancesPanel();
  }

  function openInstanceManager() {
    setActiveSection("instanceManager");
    setAccountMenuOpen(false);
    pulseInstancesPanel();
  }

  async function beginMicrosoftLogin() {
    const clientId = settingsDraft.client_id.trim();
    if (!clientId) {
      setActiveSection("settings");
      setAccountMenuOpen(false);
      setNotice("Client ID fehlt: Das ist die Application/Client ID deiner Microsoft App-Registrierung.");
      return;
    }

    setNotice("Browser oeffnet. Melde dich dort bei Microsoft an.");
    setLoginPolling(true);

    try {
      const result = await invoke<MicrosoftLoginResult>("start_microsoft_login", { clientId });
      setState(result.state);
      setSettingsDraft(result.state.settings);
      setSelectedAccountId(result.account_id);
      setNotice(result.message);
      setAccountMenuOpen(false);
    } catch (error) {
      setNotice(String(error));
    } finally {
      setLoginPolling(false);
    }
  }

  async function minimizeAppWindow() {
    try {
      await invoke<void>("minimize_window");
    } catch {
      await appWindow.minimize();
    }
  }

  async function toggleAppWindowSize() {
    try {
      await invoke<void>("toggle_window_maximize");
    } catch {
      await appWindow.toggleMaximize();
    }
  }

  async function closeAppWindow() {
    try {
      await invoke<void>("close_window");
    } catch {
      await appWindow.close();
    }
  }

  function startAppWindowDrag(event: React.MouseEvent<HTMLElement>) {
    if (event.button !== 0) return;
    void invoke<void>("start_window_drag").catch(() => appWindow.startDragging());
  }

  const logs = state.logs.slice(-8).reverse();
  const skinName = selectedAccount?.name.trim() || "Steve";
  const selectedServer = selectedProfile?.server.trim() || "Kein Server";
  const minecraftVersionOptions = useMemo(
    () => mergeSelectedOption(versionOptions.minecraft_versions, draft?.version || selectedProfile?.version),
    [versionOptions.minecraft_versions, draft?.version, selectedProfile?.version],
  );
  const fabricLoaderOptions = useMemo(
    () => mergeSelectedOption(versionOptions.fabric_loader_versions, draft?.loader_version || "latest"),
    [versionOptions.fabric_loader_versions, draft?.loader_version],
  );

  return (
    <div className="app">
      <aside className="rail">
        <div className="brand-mark">
          <img src={sonarLogo} alt="SonarClient" />
        </div>
        <NavButton
          active={activeSection === "play"}
          icon={<Gamepad2 />}
          label="Spielen"
          onClick={() => {
            setActiveSection("play");
            setAccountMenuOpen(false);
          }}
        />
        <NavButton
          active={activeSection === "instances" || activeSection === "instanceManager"}
          icon={<Boxes />}
          label="Instanzen"
          onClick={showInstancesPanel}
          onDoubleClick={openInstanceManager}
        />
        <NavButton
          active={activeSection === "log"}
          icon={<Newspaper />}
          label="Log"
          onClick={() => {
            setActiveSection("log");
            setAccountMenuOpen(false);
          }}
        />
        <NavButton
          active={activeSection === "settings"}
          icon={<Settings />}
          label="Setup"
          onClick={() => {
            setActiveSection("settings");
            setAccountMenuOpen(false);
          }}
        />
      </aside>

      <main className="content">
        <header className="topbar">
          <div className="title-block drag-region" data-tauri-drag-region onMouseDown={startAppWindowDrag}>
            <div>
              <div className="eyebrow">Launcher</div>
              <h1>{selectedProfile?.name ?? "SonarClient"}</h1>
            </div>
          </div>
          <div className="drag-fill drag-region" data-tauri-drag-region onMouseDown={startAppWindowDrag} />
          <div className="window-tools">
            <div className="account-menu">
              <button className="account-trigger" onClick={() => setAccountMenuOpen((open) => !open)}>
                <img src={`https://mc-heads.net/avatar/${encodeURIComponent(skinName)}/32`} alt="" />
                <span>
                  <strong>{selectedAccount?.name ?? "Steve"}</strong>
                  <em>{selectedAccount?.kind ?? "Offline"}</em>
                </span>
              </button>
                  {accountMenuOpen && (
                <div className="account-popover">
                  <div className="account-popover-head">
                    <strong>Hot Swap</strong>
                    <span>{state.accounts.length} Accounts</span>
                  </div>
                  <button
                    className={`account-option ${!selectedAccountId ? "active" : ""}`}
                    onClick={() => {
                      setSelectedAccountId("");
                      setNotice("");
                      setAccountMenuOpen(false);
                    }}
                  >
                    <img src="https://mc-heads.net/avatar/Steve/32" alt="" />
                    <span>
                      <strong>Steve</strong>
                      <em>Offline</em>
                    </span>
                  </button>
                  {state.accounts.map((account) => (
                    <div key={account.id} className={`account-option account-option-row ${account.id === selectedAccountId ? "active" : ""}`}>
                      <button
                        className="account-pick"
                        onClick={() => {
                          setSelectedAccountId(account.id);
                          setNotice("");
                          setAccountMenuOpen(false);
                        }}
                      >
                        <img src={`https://mc-heads.net/avatar/${encodeURIComponent(account.name)}/32`} alt="" />
                        <span>
                          <strong>{account.name}</strong>
                          <em>{account.kind}</em>
                        </span>
                      </button>
                      <button
                        className="tiny"
                        title="Account entfernen"
                        onClick={() => {
                          void run(() => refresh(invoke<LauncherState>("remove_account", { id: account.id })));
                        }}
                      >
                        <X size={12} />
                      </button>
                    </div>
                  ))}
                  <button className="account-login" disabled={loginPolling} onClick={() => void beginMicrosoftLogin()}>
                    <LogIn size={16} /> {loginPolling ? "Warte..." : "Microsoft Login"}
                  </button>
                  {notice && <p className="notice account-notice">{notice}</p>}
                </div>
              )}
            </div>
            <button className="chrome" onClick={() => void minimizeAppWindow()}>
              <Minus size={16} />
            </button>
            <button className="chrome" onClick={() => void toggleAppWindowSize()}>
              <Square size={14} />
            </button>
            <button className="chrome close" onClick={() => void closeAppWindow()}>
              <X size={16} />
            </button>
          </div>
        </header>

        <section className="workspace">
          {activeSection === "instanceManager" ? (
            <section className="instance-manager section-active">
              <div className="manager-header">
                <div>
                  <div className="eyebrow">Instanzen</div>
                  <h2>Instanzenmanager</h2>
                </div>
                <div className="manager-actions">
                  <button className="ghost" type="button" onClick={() => void createProfile()}>
                    <Plus size={16} /> Neu
                  </button>
                  <button className="primary" type="button" disabled={!draft || busy} onClick={() => void saveDraft()}>
                    <Save size={16} /> Speichern
                  </button>
                </div>
              </div>

              <div className="manager-body">
                <div className="manager-list" aria-label="Instanzen">
                  {state.profiles.length === 0 && <p className="empty">Keine Instanzen.</p>}
                  {state.profiles.map((profile) => (
                    <button
                      key={profile.id}
                      className={`manager-row ${profile.id === selectedProfile?.id ? "active" : ""}`}
                      onClick={() => {
                        setSelectedProfileId(profile.id);
                        setDraft({ ...profile });
                      }}
                    >
                      <div>
                        <strong>{profile.name}</strong>
                        <span>
                          {profile.loader} - {profile.version}
                        </span>
                      </div>
                      <em>{profile.memory} MB</em>
                    </button>
                  ))}
                </div>

                <div className="manager-detail">
                  {draft ? (
                    <>
                      <div className="manager-detail-title">
                        <h3>{draft.name}</h3>
                        <span>{draft.server || "Kein Server"}</span>
                      </div>
                      <div className="preset-grid">
                        <div className="preset-card">
                          <span>RAM Presets</span>
                          <div className="preset-row">
                            {RAM_PRESETS.map((memory) => (
                              <button
                                key={memory}
                                className={`preset-chip ${draft.memory === memory ? "active" : ""}`}
                                type="button"
                                onClick={() => setDraft({ ...draft, memory })}
                              >
                                {memory / 1024} GB
                              </button>
                            ))}
                          </div>
                        </div>
                        <div className="preset-card">
                          <span>Version</span>
                          <div className="preset-row">
                            {VERSION_SHORTCUTS.map((version) => (
                              <button
                                key={version}
                                className={`preset-chip ${draft.version === version ? "active" : ""}`}
                                type="button"
                                onClick={() => setDraft({ ...draft, version })}
                              >
                                {version === "latest-release" ? "Release" : "Snapshot"}
                              </button>
                            ))}
                          </div>
                        </div>
                      </div>
                      <form className="editor manager-editor" onSubmit={(event) => event.preventDefault()}>
                        <label>
                          Name
                          <input value={draft.name} onChange={(event) => setDraft({ ...draft, name: event.target.value })} />
                        </label>
                        <VersionFields
                          draft={draft}
                          minecraftOptions={minecraftVersionOptions}
                          fabricLoaderOptions={fabricLoaderOptions}
                          loading={versionOptionsLoading}
                          onChange={setDraft}
                        />
                        <div className="two">
                          <label>
                            RAM
                            <input
                              type="number"
                              min={1024}
                              step={512}
                              value={draft.memory}
                              onChange={(event) => setDraft({ ...draft, memory: Number(event.target.value) })}
                            />
                          </label>
                          <label>
                            Server
                            <input value={draft.server} onChange={(event) => setDraft({ ...draft, server: event.target.value })} />
                          </label>
                        </div>
                      </form>
                    </>
                  ) : (
                    <p className="empty">Keine Instanz ausgewaehlt.</p>
                  )}
                </div>
              </div>
            </section>
          ) : (
            <section className={`hero ${activeSection === "play" ? "section-active" : ""}`}>
              <div className="hero-bg" />
              <div className="hero-title">
                <h2>{skinName}</h2>
                <p>
                  {selectedProfile?.loader ?? "Fabric"} - {selectedProfile?.version ?? "latest-release"}
                </p>
              </div>
              <SkinRender name={skinName} />
              <div className="play-card">
                <button className="play-button" disabled={busy} onClick={() => void launch()}>
                  <Play fill="currentColor" size={32} />
                </button>
                <div>
                  <strong>{busy ? "Arbeite..." : `Starte ${selectedProfile?.version ?? ""}`}</strong>
                  <span>{selectedProfile?.loader ?? "Fabric"} - {selectedProfile?.memory ?? 4096} MB</span>
                </div>
                <button className="switch-button" onClick={() => void saveDraft()}>
                  <Save size={22} />
                </button>
              </div>
              <div className="quick-play">
                <span>QUICK PLAY</span>
                {quickplay.length === 0 && <em>Keine Serverliste gefunden</em>}
                {quickplay.map((server) => (
                  <button
                    key={`${server.name}-${server.ip}`}
                    className="quick-server"
                    title={server.ip}
                    onClick={() => {
                      if (draft) setDraft({ ...draft, server: server.ip });
                      setActiveSection("settings");
                    }}
                  >
                    {server.name || server.ip}
                  </button>
                ))}
              </div>
            </section>
          )}

          <aside className="right-column">
            <Panel
              key={`instances-${instancesPulse}`}
              title="INSTANZEN"
              highlight={activeSection === "instances" || activeSection === "instanceManager"}
              pulse={instancesPulse > 0}
              action={
                <div className="panel-tools">
                  <button className="panel-icon" title="Instanzenmanager" aria-label="Instanzenmanager" onClick={openInstanceManager}>
                    <Settings size={16} />
                  </button>
                </div>
              }
            >
              <div className="panel-status-grid">
                <div>
                  <span>Aktiv</span>
                  <strong>{selectedProfile?.name ?? "Keine Instanz"}</strong>
                </div>
                <div>
                  <span>RAM</span>
                  <strong>{selectedProfile ? `${selectedProfile.memory} MB` : "-"}</strong>
                </div>
              </div>
              <div className="profile-list">
                {state.profiles.length === 0 && (
                  <div className="empty-state">
                    <Boxes size={24} />
                    <strong>Keine Instanzen</strong>
                    <span>Erstelle eine Instanz, um Version und RAM zu setzen.</span>
                    <button className="ghost compact" onClick={() => void createProfile()}>
                      <Plus size={16} /> Neu
                    </button>
                  </div>
                )}
                {state.profiles.map((profile) => (
                  <button
                    key={profile.id}
                    className={`profile-row ${profile.id === selectedProfile?.id ? "active" : ""}`}
                    onClick={() => {
                      setSelectedProfileId(profile.id);
                      setActiveSection("instances");
                    }}
                    onDoubleClick={(event) => {
                      if (event.button === 0) openInstanceManager();
                    }}
                  >
                    <div>
                      <strong>{profile.name}</strong>
                      <span>
                        {profile.loader} - {profile.version}
                      </span>
                    </div>
                    <em>{profile.memory} MB</em>
                  </button>
                ))}
              </div>
              {state.profiles.length > 0 && (
                <div className="panel-actions">
                  <button className="ghost" onClick={() => void createProfile()}>
                    <Plus size={16} /> Neu
                  </button>
                  <button
                    className="ghost danger"
                    disabled={!selectedProfile}
                    onClick={() =>
                      selectedProfile && void run(() => refresh(invoke<LauncherState>("delete_profile", { id: selectedProfile.id })))
                    }
                  >
                    <Trash2 size={16} /> Loeschen
                  </button>
                </div>
              )}
            </Panel>

            <Panel title="PROFIL" meta="Aenderungen" highlight={activeSection === "settings"}>
              {draft ? (
                <form className="editor" onSubmit={(event) => event.preventDefault()}>
                  <div className="profile-summary">
                    <div>
                      <span>Loader</span>
                      <strong>
                        {draft.loader} - {draft.version}
                      </strong>
                    </div>
                    <div>
                      <span>Server</span>
                      <strong>{draft.server.trim() || "Kein Server"}</strong>
                    </div>
                  </div>
                  <label>
                    Name
                    <input value={draft.name} onChange={(event) => setDraft({ ...draft, name: event.target.value })} />
                  </label>
                  <VersionFields
                    draft={draft}
                    minecraftOptions={minecraftVersionOptions}
                    fabricLoaderOptions={fabricLoaderOptions}
                    loading={versionOptionsLoading}
                    onChange={setDraft}
                  />
                  <div className="two">
                    <label>
                      RAM
                      <input
                        type="number"
                        min={1024}
                        step={512}
                        value={draft.memory}
                        onChange={(event) => setDraft({ ...draft, memory: Number(event.target.value) })}
                      />
                    </label>
                    <label>
                      Server
                      <input value={draft.server} onChange={(event) => setDraft({ ...draft, server: event.target.value })} />
                    </label>
                  </div>
                  <div className="settings-block">
                    <h4>Launcher</h4>
                    <label>
                      Microsoft Client ID
                      <input
                        value={settingsDraft.client_id}
                        placeholder="Application (client) ID"
                        onChange={(event) => setSettingsDraft({ ...settingsDraft, client_id: event.target.value })}
                      />
                    </label>
                    <label>
                      Login Hook / Redirect URI
                      <input
                        value={settingsDraft.redirect_uri}
                        onChange={(event) => setSettingsDraft({ ...settingsDraft, redirect_uri: event.target.value })}
                      />
                    </label>
                    <div className="two">
                      <label>
                        Java
                        <input
                          value={settingsDraft.java_path}
                          onChange={(event) => setSettingsDraft({ ...settingsDraft, java_path: event.target.value })}
                        />
                      </label>
                      <label>
                        Minecraft Ordner
                        <input
                          value={settingsDraft.minecraft_dir}
                          onChange={(event) => setSettingsDraft({ ...settingsDraft, minecraft_dir: event.target.value })}
                        />
                      </label>
                    </div>
                  </div>
                  <button className="primary" onClick={() => void saveEditor()}>
                    <Save size={16} /> Aenderungen speichern
                  </button>
                </form>
              ) : (
                <div className="empty-state">
                  <Settings size={24} />
                  <strong>Kein Profil offen</strong>
                  <span>Lege zuerst eine Instanz an, dann kannst du sie hier bearbeiten.</span>
                  <button className="ghost compact" onClick={() => void createProfile()}>
                    <Plus size={16} /> Instanz erstellen
                  </button>
                </div>
              )}
            </Panel>
          </aside>
        </section>

        <section className={`log-panel ${activeSection === "log" ? "section-active" : ""}`}>
          <div>
            <strong>NEUIGKEITEN</strong>
            <span>Launcher Log</span>
          </div>
          <code>
            {logs.map((line, index) => (
              <span key={`${line}-${index}`}>{line}</span>
            ))}
          </code>
        </section>
      </main>
    </div>
  );
}

type VersionFieldsProps = {
  draft: Profile;
  minecraftOptions: string[];
  fabricLoaderOptions: string[];
  loading: boolean;
  onChange: (profile: Profile) => void;
};

function VersionFields({ draft, minecraftOptions, fabricLoaderOptions, loading, onChange }: VersionFieldsProps) {
  function updateLoader(loader: string) {
    onChange({
      ...draft,
      loader,
      loader_version: loader === "Fabric" ? draft.loader_version || "latest" : "",
    });
  }

  return (
    <>
      <div className="two">
        <label>
          Loader
          <select value={draft.loader} onChange={(event) => updateLoader(event.target.value)}>
            <option>Fabric</option>
            <option>Vanilla</option>
          </select>
        </label>
        <label>
          Minecraft Version
          <select
            value={draft.version}
            onChange={(event) =>
              onChange({
                ...draft,
                version: event.target.value,
                loader_version: draft.loader === "Fabric" ? "latest" : "",
              })
            }
          >
            {minecraftOptions.map((version) => (
              <option key={version} value={version}>
                {formatMinecraftVersion(version)}
              </option>
            ))}
          </select>
        </label>
      </div>
      <label>
        Fabric Loader
        <select
          value={draft.loader_version || "latest"}
          disabled={draft.loader !== "Fabric"}
          onChange={(event) => onChange({ ...draft, loader_version: event.target.value })}
        >
          {fabricLoaderOptions.map((version) => (
            <option key={version} value={version}>
              {formatFabricLoaderVersion(version)}
            </option>
          ))}
        </select>
        {loading && <span className="field-hint">Versionen werden geladen...</span>}
      </label>
    </>
  );
}

function NavButton({
  icon,
  label,
  active,
  onClick,
  onDoubleClick,
}: {
  icon: React.ReactNode;
  label: string;
  active?: boolean;
  onClick?: () => void;
  onDoubleClick?: () => void;
}) {
  return (
    <button
      className={`nav-button ${active ? "active" : ""}`}
      onClick={onClick}
      onDoubleClick={(event) => {
        if (event.button === 0) onDoubleClick?.();
      }}
    >
      {icon}
      <span>{label}</span>
    </button>
  );
}

function Panel({
  title,
  meta,
  action,
  highlight,
  pulse,
  children,
}: {
  title: string;
  meta?: string;
  action?: React.ReactNode;
  highlight?: boolean;
  pulse?: boolean;
  children: React.ReactNode;
}) {
  return (
    <section className={`panel ${highlight ? "section-active" : ""} ${pulse ? "panel-flash" : ""}`}>
      <header>
        <h3>{title}</h3>
        <div className="panel-meta">{action ?? <span>{meta}</span>}</div>
      </header>
      {children}
    </section>
  );
}

function SkinRender({ name }: { name: string }) {
  const safeName = encodeURIComponent(name || "Steve");

  return (
    <div className="skin-stage" aria-label={`Minecraft Skin von ${name}`}>
      <img className="skin-render" src={`https://mc-heads.net/body/${safeName}/right`} alt="" draggable={false} />
    </div>
  );
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
