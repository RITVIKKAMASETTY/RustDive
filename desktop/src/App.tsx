import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { type FormEvent, useEffect, useReducer, useState } from "react";
import { History } from "./History";
import type { Asking, Message, Mode, Request } from "./messages";
import { Setup } from "./Setup";
import { initialState, update } from "./state";

const STATUS_TEXT = {
  idle: "Ready",
  listening: "Listening… say your task, then pause",
  loading: "Loading the speech model…",
  always_listening: "Listening… say “Computer” and then your task",
  working: "Working",
  stopping: "Stopping…",
};

export function App() {
  const [state, dispatch] = useReducer(update, initialState);
  const [mode, setMode] = useState<Mode>("vision");
  const [asking, setAsking] = useState<Asking>("never");
  const busy = state.status !== "idle";

  useEffect(() => {
    const listening = listen<Message>("agent", (event) =>
      dispatch({ type: "message", message: event.payload }),
    );
    return () => void listening.then((stopListening) => stopListening());
  }, []);

  async function start(request: Request) {
    const status = { run: "working", listen: "listening", keep_listening: "loading" } as const;
    dispatch({ type: "started", status: status[request.type] });
    try {
      await invoke("start", { request });
    } catch (error) {
      dispatch({ type: "message", message: { type: "failed", data: String(error) } });
    }
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    const goal = state.goal.trim();
    if (goal && !busy) void start({ type: "run", goal, mode, asking });
  }

  function stop() {
    dispatch({ type: "stopping" });
    void invoke("stop");
  }

  return (
    <main>
      {!busy && <Setup />}
      <form onSubmit={submit}>
        <label htmlFor="goal">What should I do?</label>
        <textarea
          id="goal"
          rows={3}
          placeholder="Open TextEdit and write a shopping list"
          value={state.goal}
          disabled={busy}
          onChange={(event) => dispatch({ type: "goal", goal: event.target.value })}
          onKeyDown={(event) => {
            // Enter starts, Shift+Enter adds a line. Ignore Enter while choosing a character.
            if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
              submit(event);
            }
          }}
        />

        <label className="option">
          <input
            type="checkbox"
            checked={mode === "vision"}
            disabled={busy}
            onChange={(event) => setMode(event.target.checked ? "vision" : "text_only")}
          />
          Send screenshots to Groq
        </label>
        <p className="hint">
          {mode === "vision"
            ? "Groq receives pictures of your main screen and the text on it."
            : "Groq receives the text on your main screen, but no pictures."}
        </p>

        <label className="option">
          Ask me first
          <select
            value={asking}
            disabled={busy}
            onChange={(event) => setAsking(event.target.value as Asking)}
          >
            <option value="never">Never</option>
            <option value="once">Once per task, and before risky steps</option>
            <option value="every_step">Before every step</option>
          </select>
        </label>
        {asking === "never" && (
          <p className="hint">I act without asking, even if a step sends or deletes something.</p>
        )}

        <p className="hint">
          This window hides while I work. To stop, choose Stop in a pop-up, push the mouse into the
          top-left corner, or click RustDive in the Dock.
        </p>

        <div className="buttons">
          {busy ? (
            <button type="button" className="stop" disabled={state.status === "stopping"} onClick={stop}>
              Stop
            </button>
          ) : (
            <>
              <button type="submit" className="primary" disabled={!state.goal.trim()}>
                Start
              </button>
              <button type="button" onClick={() => void start({ type: "listen" })}>
                Speak
              </button>
              <button
                type="button"
                onClick={() => void start({ type: "keep_listening", mode, asking })}
              >
                Keep listening
              </button>
            </>
          )}
          <span role="status">{STATUS_TEXT[state.status]}</span>
        </div>
      </form>

      {state.status === "always_listening" && (
        <p className="hint">
          Say “Computer, stop” to stop a task, or “Computer, goodbye” to finish. Your voice never
          leaves this Mac. {state.hint}
        </p>
      )}

      <History steps={state.steps} working={state.status === "working"} />

      {state.result && (
        <p className={`result ${state.result.kind}`} role="alert">
          {state.result.text}
        </p>
      )}
      {state.usage && <p className="hint">{state.usage}</p>}
    </main>
  );
}
