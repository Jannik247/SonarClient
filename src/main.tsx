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
  Users,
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

type SectionId = "play" | "instances" | "instanceManager" | "accounts" | "log" | "settings";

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

function App() {
  const [state, setState] = useState<LauncherState>(emptyState);
  const [selectedProfileId, setSelectedProfileId] = useState("");
  const [selectedAccountId, setSelectedAccountId] = useState("");
  const [draft, setDraft] = useState<Profile | null>(null);
  const [settingsDraft, setSettingsDraft] = useState<LauncherSettings>(emptyState.settings);
  const [quickplay, setQuickplay] = useState<ServerEntry[]>([]);
  const [loginPolling, setLoginPolling] = useState(false);
  const [activeSection, setActiveSection] = useState<SectionId>("play");
  const [instancesPulse, setInstancesPulse] = useState(0);
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);

  const selectedProfile = useMemo(
    () => state.profiles.find((profile) => profile.id === selectedProfileId) ?? state.profiles[0],
    [state.profiles, selectedProfileId],
  );

  const selectedAccount = useMemo(
    () => state.accounts.find((account) => account.id === selectedAccountId) ?? state.accounts[0],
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
    if (!result.accounts.some((account) => account.id === selectedAccountId)) {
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

  async function saveSettings() {
    await run(() => refresh(invoke<LauncherState>("save_settings", { settings: settingsDraft })));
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
    pulseInstancesPanel();
  }

  function openInstanceManager() {
    setActiveSection("instanceManager");
    pulseInstancesPanel();
  }

  function showAccounts() {
    setActiveSection("accounts");
    setNotice("");
  }

  async function beginMicrosoftLogin() {
    const clientId = settingsDraft.client_id.trim();
    if (!clientId) {
      setActiveSection("settings");
      setNotice("Client ID fehlt: Das ist die Application/Client ID deiner Microsoft App-Registrierung.");
      return;
    }

    setActiveSection("accounts");
    setNotice("Browser oeffnet. Melde dich dort bei Microsoft an.");
    setLoginPolling(true);

    try {
      const result = await invoke<MicrosoftLoginResult>("start_microsoft_login", { clientId });
      setState(result.state);
      setSettingsDraft(result.state.settings);
      setSelectedAccountId(result.account_id);
      setNotice(result.message);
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

  return (
    <div className="app">
      <aside className="rail">
        <div className="brand-mark">
          <img src={sonarLogo} alt="SonarClient" />
        </div>
        <NavButton active={activeSection === "play"} icon={<Gamepad2 />} label="Spielen" onClick={() => setActiveSection("play")} />
        <NavButton
          active={activeSection === "instances" || activeSection === "instanceManager"}
          icon={<Boxes />}
          label="Instanzen"
          onClick={showInstancesPanel}
          onDoubleClick={openInstanceManager}
        />
        <NavButton
          active={activeSection === "accounts"}
          icon={<Users />}
          label="Accounts"
          onClick={() => setActiveSection("accounts")}
        />
        <NavButton active={activeSection === "log"} icon={<Newspaper />} label="Log" onClick={() => setActiveSection("log")} />
        <NavButton
          active={activeSection === "settings"}
          icon={<Settings />}
          label="Setup"
          onClick={() => setActiveSection("settings")}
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
            <select value={selectedAccountId} onChange={(event) => setSelectedAccountId(event.target.value)}>
              <option value="">Steve</option>
              {state.accounts.map((account) => (
                <option key={account.id} value={account.id}>
                  {account.name}
                </option>
              ))}
            </select>
            <button className="ghost" onClick={showAccounts}>
              <Users size={16} /> Accounts
            </button>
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
                        <div className="two">
                          <label>
                            Loader
                            <select value={draft.loader} onChange={(event) => setDraft({ ...draft, loader: event.target.value })}>
                              <option>Fabric</option>
                              <option>Vanilla</option>
                            </select>
                          </label>
                          <label>
                            Version
                            <input value={draft.version} onChange={(event) => setDraft({ ...draft, version: event.target.value })} />
                          </label>
                        </div>
                        <label>
                          Loader Version
                          <input
                            value={draft.loader_version}
                            placeholder="latest"
                            onChange={(event) => setDraft({ ...draft, loader_version: event.target.value })}
                          />
                        </label>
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
                  <button className="panel-icon" title="Neue Instanz" aria-label="Neue Instanz" onClick={() => void createProfile()}>
                    <Plus size={16} />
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
              <div className="panel-actions">
                <button className="ghost" onClick={() => void createProfile()}>
                  <Plus size={16} /> Neu
                </button>
                <button
                  className="ghost danger"
                  onClick={() =>
                    selectedProfile && void run(() => refresh(invoke<LauncherState>("delete_profile", { id: selectedProfile.id })))
                  }
                >
                  <Trash2 size={16} /> Loeschen
                </button>
              </div>
            </Panel>

            <Panel title="ACCOUNTS" meta={`${state.accounts.length} Accounts`} highlight={activeSection === "accounts"}>
              <div className="panel-status-grid">
                <div>
                  <span>Ausgewaehlt</span>
                  <strong>{selectedAccount?.name ?? "Steve"}</strong>
                </div>
                <div>
                  <span>Typ</span>
                  <strong>{selectedAccount?.kind ?? "Offline"}</strong>
                </div>
              </div>
              <div className="login-card">
                <button className="primary" disabled={loginPolling} onClick={() => void beginMicrosoftLogin()}>
                  <LogIn size={16} /> {loginPolling ? "Warte..." : "Microsoft Login"}
                </button>
                <p className="login-hint">Offizielle Microsoft-Seite im Browser, Rueckmeldung danach hier und im Browser.</p>
              </div>
              {notice && <p className="notice">{notice}</p>}
              <div className="account-list">
                {state.accounts.length === 0 && (
                  <div className="empty-state">
                    <Users size={24} />
                    <strong>Steve-Modus aktiv</strong>
                    <span>Microsoft Login bleibt hier, sobald Mojang/Microsoft sauber antwortet.</span>
                  </div>
                )}
                {state.accounts.map((account) => (
                  <div
                    key={account.id}
                    className={`account-row ${account.id === selectedAccountId ? "active" : ""}`}
                    role="button"
                    tabIndex={0}
                    onClick={() => {
                      setSelectedAccountId(account.id);
                      setActiveSection("accounts");
                    }}
                    onKeyDown={(event) => {
                      if (event.key === "Enter" || event.key === " ") {
                        setSelectedAccountId(account.id);
                        setActiveSection("accounts");
                      }
                    }}
                  >
                    <img src={`https://mc-heads.net/avatar/${encodeURIComponent(account.name)}/32`} alt="" />
                    <strong>{account.name}</strong>
                    <em>{account.kind}</em>
                    <button
                      className="tiny"
                      onClick={(event) => {
                        event.stopPropagation();
                        void run(() => refresh(invoke<LauncherState>("remove_account", { id: account.id })));
                      }}
                    >
                      <X size={12} />
                    </button>
                  </div>
                ))}
              </div>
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
                  <div className="two">
                    <label>
                      Loader
                      <select value={draft.loader} onChange={(event) => setDraft({ ...draft, loader: event.target.value })}>
                        <option>Fabric</option>
                        <option>Vanilla</option>
                      </select>
                    </label>
                    <label>
                      Version
                      <input value={draft.version} onChange={(event) => setDraft({ ...draft, version: event.target.value })} />
                    </label>
                  </div>
                  <label>
                    Loader Version
                    <input
                      value={draft.loader_version}
                      placeholder="latest"
                      onChange={(event) => setDraft({ ...draft, loader_version: event.target.value })}
                    />
                  </label>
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
                    <button className="ghost" type="button" onClick={() => void saveSettings()}>
                      <Save size={16} /> Setup speichern
                    </button>
                  </div>
                  <button className="primary" onClick={() => void saveDraft()}>
                    <Save size={16} /> Speichern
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
