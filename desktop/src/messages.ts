// These match src/worker/message.rs and src/agent/event.rs in the Rust library.

export type Mode = "vision" | "text_only";

export type Asking = "never" | "once" | "every_step";

export type Request =
  | { type: "run"; goal: string; mode: Mode; asking: Asking }
  | { type: "listen" }
  | { type: "keep_listening"; mode: Mode; asking: Asking };

export type AgentEvent =
  | { type: "thinking"; data: { step: number; elements: number } }
  | { type: "decided"; data: { reason: string; action: string } }
  | { type: "waiting"; data: { seconds: number } }
  | { type: "without_picture" }
  | { type: "asking" }
  | { type: "allowed" }
  | { type: "skipped" }
  | { type: "effect"; data: string }
  | { type: "rejected"; data: string }
  | { type: "failed"; data: string }
  | { type: "problem"; data: string };

export type Message =
  | { type: "event"; data: AgentEvent }
  | { type: "usage"; data: string }
  | { type: "listening" }
  | { type: "hint"; data: string }
  | { type: "task"; data: string }
  | { type: "task_done"; data: { good: boolean; text: string } }
  | { type: "finished"; data: string }
  | { type: "heard"; data: string }
  | { type: "stopped" }
  | { type: "failed"; data: string };
