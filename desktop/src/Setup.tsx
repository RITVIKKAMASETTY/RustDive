import { invoke } from "@tauri-apps/api/core";
import { type FormEvent, useEffect, useState } from "react";

type SettingsPage = "accessibility" | "screen_recording";
type SetupState = { has_key: boolean } & Record<SettingsPage, boolean>;

const PERMISSIONS: { page: SettingsPage; name: string; why: string }[] = [
  { page: "accessibility", name: "Accessibility", why: "to use the mouse and keyboard" },
  { page: "screen_recording", name: "Screen Recording", why: "to see your windows" },
];

export function Setup() {
  const [setup, setSetup] = useState<SetupState>();
  const [key, setKey] = useState("");
  const [error, setError] = useState("");

  async function refresh() {
    try {
      setSetup(await invoke<SetupState>("setup"));
    } catch (problem) {
      setError(String(problem));
    }
  }

  // Look again on return, because you may have just changed something in System Settings.
  useEffect(() => {
    const onFocus = () => void refresh();
    onFocus();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);

  async function saveKey(event: FormEvent) {
    event.preventDefault();
    setError("");
    try {
      await invoke("save_key", { key });
      setKey("");
      await refresh();
    } catch (problem) {
      setError(String(problem));
    }
  }

  if (!setup) return error ? <p className="result bad">{error}</p> : null;

  const missing = PERMISSIONS.filter(({ page }) => !setup[page]);
  const ready = setup.has_key && missing.length === 0;

  return (
    <details className="setup" open={!ready || undefined}>
      <summary>{ready ? "Setup" : "Finish setup"}</summary>

      <form onSubmit={saveKey}>
        <label htmlFor="key">Groq API key {setup.has_key && "(already set)"}</label>
        <div className="buttons">
          <input
            id="key"
            type="password"
            autoComplete="off"
            value={key}
            onChange={(event) => setKey(event.target.value)}
          />
          <button type="submit" disabled={!key.trim()}>
            Save
          </button>
        </div>
        <p className="hint">Kept in your Mac's Keychain.</p>
      </form>

      {missing.map(({ page, name, why }) => (
        <div className="buttons" key={page}>
          <button type="button" onClick={() => void invoke("open_settings", { page })}>
            Allow {name}
          </button>
          <span className="hint">{why}</span>
        </div>
      ))}
      {missing.length > 0 && (
        <p className="hint">After allowing these, quit RustDive and open it again.</p>
      )}

      {error && (
        <p className="result bad" role="alert">
          {error}
        </p>
      )}
    </details>
  );
}
