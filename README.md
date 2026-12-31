# RustDive

An AI agent for macOS, written in Rust. Give it a task by typing or speaking. It looks at your
screen, decides what to do, and uses the mouse and keyboard, asking you before each action.

> **Early prototype.** The parts are tested separately, but the whole agent has had little real use.

## How it works

```
look → decide → check → ask you → act → repeat
```

- **Look:** a screenshot, the front window's buttons and fields (Accessibility API; apps that hide
  them are asked to share them while the agent runs), and any other text on the screen (Apple Vision
  OCR). This happens on your Mac.
- **Decide:** a model on Groq picks one action from a fixed list.
- **Check and ask:** actions outside the limits are refused, and you approve the rest.
- **Act:** the mouse or keyboard does it, after checking the target hasn't changed.

## Set up

You need a Mac, [Rust](https://rustup.rs), Node.js and a [Groq API key](https://console.groq.com/keys).

Allow these in System Settings → Privacy & Security, then reopen the app:

| Permission | Why |
|---|---|
| Accessibility | To use the mouse and keyboard and read buttons |
| Screen & System Audio Recording | To see your windows |
| Microphone | Only for spoken tasks |

For the command line, allow the terminal app you use. For the desktop app, allow RustDive.

### Recognising icons (optional)

```bash
./scripts/download-models.sh
```

This downloads about 660 MB: a
[Core ML version](https://huggingface.co/1of2/omniparser-v2-coreml) of Microsoft's OmniParser v2
(MIT licence). It needs macOS 15 or later on Apple Silicon.

### Listening all the time (optional)

```bash
./scripts/download-speech-model.sh
cargo run --release -- --listen
```

The download is a 190 MB English [Whisper](https://huggingface.co/ggerganov/whisper.cpp) model (MIT
licence). Building it needs CMake (`brew install cmake`).

Say "Computer, open TextEdit". Say "Computer, stop" to stop a task, or "Computer, goodbye" to finish.
You still approve each action in a pop-up.

## Desktop app

```bash
cd desktop
npm install
npx tauri dev      # run while developing
npx tauri build    # make target/release/bundle/macos/RustDive.app
```

Enter your Groq key in the window. It's kept in the macOS Keychain.

## Command line

Put your key in a file named `.env`:

```
GROQ_API_KEY=your_key
```

```bash
cargo run --release -- --check            # check permissions, key and models
cargo run --release -- --dry-run "Open TextEdit"    # show the first action, but do nothing
cargo run --release -- "Open TextEdit"
cargo run --release -- --voice --speak    # say the task, hear the result
cargo run --release -- --text-only "..."  # never send screenshots
cargo run --release -- --log              # what happened in the last run
cargo run --release -- --look             # show what the agent sees, without doing anything
```

### Benchmarks

```bash
cargo run --release -- --bench               # every task in benchmarks/tasks.json
cargo run --release -- --bench --text-only   # the same, without screenshots
cargo run --release -- --report              # compare the results so far
```

You still approve each action, but your thinking time isn't counted. A task only passes if the app's
own window shows the right result, whatever the AI claims. Results stay on your Mac, in
`benchmarks/results.jsonl`, and hold numbers and names only.

### Groq's limits

The free plan currently allows each model about 100 requests a day, and 7,000 to 8,000 tokens a
minute ([details](https://console.groq.com/docs/rate-limits)). One step is one request of roughly
4,000 tokens with a picture, or 2,000 without, so expect one or two steps a minute with pictures.

When the vision model reaches its limit, the agent uses the text model for that step, or waits. Every
run ends by showing how many requests are left today.

Optional settings: `GROQ_MODEL`, `GROQ_VISION_MODEL`, `GROQ_SPEECH_MODEL`.

## Stopping it

Choose **Stop** in a pop-up, push the mouse into the top-left corner, press Ctrl+C in the terminal,
or press Stop in the desktop app. It also stops after 15 steps or 3 failures in a row.

## Privacy

- Each step sends Groq the text on your main screen and, unless you turn it off, a screenshot.
- Common API key formats and card numbers are hidden in the text. **Screenshots are not censored.**
- The last run's steps are saved on your Mac in `logs/last-run.txt`, including any text it typed.
- Password fields marked as secure are never read.
- With the speech model, recordings are turned into text on your Mac and never sent. Without it, they
  are sent to Groq. They are never saved to disk.
- While `--listen` runs, the microphone stays on. Speech that doesn't start with "Computer" is
  thrown away and not logged. Once a task starts, the usual text and screenshots go to Groq.

## Tests

```bash
cargo test --workspace
cd desktop && npm test
```
