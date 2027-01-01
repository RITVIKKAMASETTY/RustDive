import type { AgentEvent, Message } from "./messages";

export type Step = {
  number: number;
  reason?: string;
  action?: string;
  /** True while a pop-up is waiting for the user's answer. */
  waiting?: boolean;
  notes: { kind: "info" | "bad"; text: string }[];
};

export type State = {
  /** "listening" is for one task. "always_listening" goes on until the user stops it. */
  status: "idle" | "listening" | "loading" | "always_listening" | "working" | "stopping";
  goal: string;
  steps: Step[];
  usage?: string;
  /** Something to tell the user while listening. */
  hint?: string;
  result?: { kind: "good" | "neutral" | "bad"; text: string };
};

export type Update =
  | { type: "goal"; goal: string }
  | { type: "started"; status: "listening" | "loading" | "working" }
  | { type: "stopping" }
  | { type: "message"; message: Message };

export const initialState: State = { status: "idle", goal: "", steps: [] };

export function update(state: State, change: Update): State {
  switch (change.type) {
    case "goal":
      return { ...state, goal: change.goal };
    case "started":
      return { status: change.status, goal: state.goal, steps: [] };
    case "stopping":
      return state.status === "idle" ? state : { ...state, status: "stopping" };
    case "message":
      return receive(state, change.message);
  }
}

function receive(state: State, message: Message): State {
  switch (message.type) {
    case "event":
      return { ...state, steps: addEvent(state.steps, message.data) };
    case "usage":
      return { ...state, usage: message.data };
    case "listening":
      return { ...state, status: unlessStopping(state, "always_listening") };
    case "hint":
      return { ...state, hint: message.data };
    case "task":
      return {
        ...state,
        status: unlessStopping(state, "working"),
        goal: message.data,
        steps: [],
        hint: undefined,
        result: undefined,
      };
    case "task_done":
      return {
        ...state,
        status: unlessStopping(state, "always_listening"),
        result: { kind: message.data.good ? "good" : "bad", text: message.data.text },
      };
    case "heard":
      return { ...state, status: "idle", goal: message.data };
    case "finished":
      return { ...state, status: "idle", result: { kind: "good", text: message.data } };
    case "stopped":
      return { ...state, status: "idle", result: { kind: "neutral", text: "Stopped" } };
    case "failed":
      return { ...state, status: "idle", result: { kind: "bad", text: message.data } };
  }
}

/** Once the user has pressed Stop, late messages mustn't make it look as if it goes on. */
function unlessStopping(state: State, status: State["status"]): State["status"] {
  return state.status === "stopping" ? "stopping" : status;
}

function addEvent(steps: Step[], event: AgentEvent): Step[] {
  if (event.type === "thinking") {
    return [...steps, { number: event.data.step, notes: [] }];
  }

  // Everything else belongs to the step that's in progress.
  const current = steps.at(-1);
  if (!current) return steps;

  return [...steps.slice(0, -1), addToStep(current, event)];
}

function addToStep(step: Step, event: Exclude<AgentEvent, { type: "thinking" }>): Step {
  const note = (kind: "info" | "bad", text: string) => ({
    ...step,
    notes: [...step.notes, { kind, text }],
  });

  switch (event.type) {
    case "decided":
      return { ...step, ...event.data };
    case "waiting":
      return note("info", `Reached Groq's limit for now, waiting ${event.data.seconds}s`);
    case "without_picture":
      return note("info", "Vision limit reached, using only text for this step");
    case "asking":
      return { ...step, waiting: true };
    case "allowed":
      return { ...step, waiting: false };
    case "effect":
      return note("info", `Result: ${event.data}`);
    case "skipped":
      return { ...note("info", "You skipped this"), waiting: false };
    case "rejected":
      return note("bad", `Not allowed: ${event.data}`);
    case "failed":
      return note("bad", `Didn't work: ${event.data}`);
    case "problem":
      return note("bad", event.data);
  }
}
