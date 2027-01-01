import { expect, test } from "vitest";
import type { Message } from "./messages";
import { initialState, type State, update } from "./state";

const receive = (state: State, ...messages: Message[]) =>
  messages.reduce((now, message) => update(now, { type: "message", message }), state);

const working = update({ ...initialState, goal: "Save" }, { type: "started", status: "working" });

test("groups events under the step they belong to", () => {
  const state = receive(
    working,
    { type: "event", data: { type: "thinking", data: { step: 1, elements: 9 } } },
    { type: "event", data: { type: "decided", data: { reason: "To save", action: "click Save" } } },
    { type: "event", data: { type: "effect", data: "the screen changed" } },
    { type: "event", data: { type: "thinking", data: { step: 2, elements: 9 } } },
  );

  expect(state.steps).toHaveLength(2);
  expect(state.steps[0]).toMatchObject({ number: 1, action: "click Save" });
  expect(state.steps[0]?.notes).toHaveLength(1);
  expect(state.steps[1]?.notes).toHaveLength(0);
});

test("knows when a pop-up is waiting for an answer", () => {
  const asking = receive(
    working,
    { type: "event", data: { type: "thinking", data: { step: 1, elements: 9 } } },
    { type: "event", data: { type: "asking" } },
  );
  expect(asking.steps[0]?.waiting).toBe(true);

  for (const type of ["allowed", "skipped"] as const) {
    expect(receive(asking, { type: "event", data: { type } }).steps[0]?.waiting).toBe(false);
  }
});

test("speech fills in the task but does not start it", () => {
  const listening = update(initialState, { type: "started", status: "listening" });
  const state = receive(listening, { type: "heard", data: "Open TextEdit" });

  expect(state).toMatchObject({ status: "idle", goal: "Open TextEdit", steps: [] });
});

test("every ending makes the window usable again", () => {
  const endings: Message[] = [
    { type: "finished", data: "Done" },
    { type: "stopped" },
    { type: "failed", data: "No key" },
  ];

  for (const ending of endings) {
    const state = receive(update(working, { type: "stopping" }), ending);
    expect(state.status).toBe("idle");
    expect(state.result).toBeDefined();
  }
});

test("a new task clears the last one but keeps the text", () => {
  const finished = receive(working, { type: "finished", data: "Done" });
  const again = update(finished, { type: "started", status: "working" });

  expect(again).toEqual({ status: "working", goal: "Save", steps: [] });
});

test("keeps listening between spoken tasks", () => {
  const loading = update(initialState, { type: "started", status: "loading" });
  const busy = receive(loading, { type: "listening" }, { type: "task", data: "open Notes" });
  expect(busy).toMatchObject({ status: "working", goal: "open Notes", steps: [] });

  const ready = receive(busy, { type: "task_done", data: { good: true, text: "Opened" } });
  expect(ready).toMatchObject({ status: "always_listening", result: { kind: "good" } });

  const next = receive(ready, { type: "task", data: "close it" });
  expect(next.result).toBeUndefined();

  const stopping = update(next, { type: "stopping" });
  expect(receive(stopping, { type: "listening" }).status).toBe("stopping");
});
