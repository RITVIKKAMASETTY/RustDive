import { useEffect, useRef } from "react";
import type { Step } from "./state";

export function History({ steps, working }: { steps: Step[]; working: boolean }) {
  const end = useRef<HTMLLIElement>(null);

  // Keep the newest step in view.
  useEffect(() => end.current?.scrollIntoView({ block: "nearest" }), [steps]);

  if (steps.length === 0) return null;

  return (
    <ol className="history" aria-label="Steps so far">
      {steps.map((step) => (
        <li key={step.number}>
          <strong>{step.action ?? "Thinking…"}</strong>
          {step.reason && <p>{step.reason}</p>}
          {working && step.waiting && <p className="note">Answer the pop-up to continue.</p>}
          {step.notes.map((note, index) => (
            <p key={index} className={`note ${note.kind}`}>
              {note.text}
            </p>
          ))}
        </li>
      ))}
      <li ref={end} className="end" aria-hidden />
    </ol>
  );
}
