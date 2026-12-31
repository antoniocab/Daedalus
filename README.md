**English** · [Español](README.es.md)

<img src="apps/desktop/mark.png" alt="Daedalus logo" width="144" height="144">

# Daedalus

[MIT license](LICENSE) · [Clone and build](#clone-and-build) · [Enable Gitleaks](#secret-scanning-with-gitleaks)

**One desktop interface for macOS, Windows, and Linux, powered by Legion in Rust.**

The project starts with a conversation. Ask why a decision was made six months ago, hand a change to an agent, and review the result alongside the code and tests that support it.

The planned desktop experience gives each project its own tab, conversations, terminal, and memory. Chat is the main view. Open a text file from **Files** to edit it, then return to the same conversation. Diffs appear in **Git**.

## Legion 0.1.0-dev · Getting started

Use `/clock-format` on macOS to try 24-hour time in the bundled clock, verify it after relaunch and restore the previous format. Use `/clock-format restore` after an interrupted trial. The setting belongs to the project’s local test profile and leaves system time settings untouched.

On macOS, run `/clock` to test two bundled AppKit clock builds. After a separate confirmation, Daedalus enters 65 seconds, presses Convert and compares the two results. Switching windows stops the test. This cooperative test runs locally without a model.

On macOS, use the lock or shield next to the model to disable Computer Use, ask each time (default), or automatically allow the bundled clock check for this project. `/computer` runs locally. `/computer comprobar Reloj` asks the selected direct model to propose the check and can consume quota. Neither path grants general desktop access. [Scope and permissions](COMPUTER_USE.md#m42--permisos-por-proyecto-y-solicitudes-del-modelo)

Use `/usage` to see cached account windows and reset times. Register aliases and confirm a refresh for Codex, OpenCode Go or Claude Code. Automatic quota management for `/goal` requires explicit project authorization at host startup and an opt-in policy for each goal. See [desktop quota settings](apps/desktop/README.md#cuotas-y-ventanas-de-uso).

Use `/model` to pick a direct model or `/agents` to choose a coordinator, executor and reviewer with separate effort settings. The picker folds above the message. Open **Equipo** in the header to save project defaults. Use `/providers` to inspect local adapters and set model IDs, and `/effort` for manual or automatic effort. Local detection does not check sign-in or quota.

Type `/` in desktop chat for local commands or `/goal Fix the failing test` to configure an autonomous team cycle. Review the files, models and call budget before starting. The latest goal stays linked to its thread. Approval and application are separate steps. See [desktop commands](apps/desktop/README.md#comandos-y-objetivos).

[Build the first macOS desktop client](apps/desktop/README.md) to open projects in tabs, browse files and Git diffs, and try persistent chat. Cabra echoes messages locally by default. On restart, Daedalus restores tabs and the selected conversation in each project. Edit UTF-8 files up to 128 KiB in Files and save with ⌘S. Right-click a file to choose another app or reveal it in Finder. In Git, review diffs, stage or unstage individual files, discard unstaged edits to a tracked text file after reviewing them, commit staged changes and separately confirm a push to the same branch on `origin`. Open Terminal to choose a local shell for the active project. Hiding the panel keeps it running. The shell has your account’s permissions. Enter sends only your message to the selected model. Shift+Enter adds a line. Open **Contexto** to include earlier turns, project files or graph memories. Daedalus asks you to review this extra context before sending. You can also require confirmation for every external message per project. If an attachment changes on disk during review, Daedalus stops the send so you can review it again. [macOS acceptance tests (Spanish)](apps/desktop/README.md#aceptación-m395)

Use the conversation menu to archive a thread, restore it from **Archivadas**, or delete it after reviewing which decisions to keep. **Memoria del proyecto** lets you add and edit decisions, pin them or exclude them from the next external chat message. Shared sources survive deletion. Earlier backups and provider histories are unaffected. [Conversation and memory controls](apps/desktop/README.md#conversaciones-y-memoria).

Legion `0.1.0-dev` is the [alpha candidate](piloto/d024/RESULTADOS.md#d-02424) after 344 tests and 50 rounds on macOS arm64 with simulated providers. No alpha has been published.

### One interface across three desktops

Open [Mapa.html](Mapa.html) locally and switch between macOS, Windows, and Linux below the window. Try opening the terminal or typing a draft before switching. Window controls, shortcuts, and materials are simulated. The mockup runs offline with sample data.

React and TypeScript provide one shared interface. The first adapter uses AppKit and WKWebView with a bundled Legion host. Windows and Linux adapters are planned. [Roadmap](PLAN.md)

### Clone and build

You need Git, stable Rust, and Cargo.

```sh
git clone https://github.com/antoniocab/Daedalus.git
cd Daedalus
```

If you plan to contribute, enable the Gitleaks hooks once per clone before your first commit. [Secret scanning with Gitleaks](#secret-scanning-with-gitleaks)

Build from the repository root. The first build may download dependencies. Cargo builds SQLite with the engine.

```sh
cargo build --locked --release
./target/release/legion doctor
```

These steps were tested on Apple Silicon Macs. Linux validation is pending and Windows still needs a host transport. The shared desktop interface is a mockup. To run the CLI from the repository, use `cargo run --locked --bin legion --` followed by the arguments.

### Autonomous cycle with final approval

Project Discovery selects checks for each component in automatic, manual, or assisted mode. The `discover` command previews the local plan. The `verify` command runs the checks for the Rust, Python, and JavaScript sample. [Project Discovery and pilot D-014 (Spanish)](piloto/DISCOVERY.md) Assisted verification uses an OpenCode advisor. Automatic and manual verification work without that advisor.

```sh
./target/release/legion --project piloto/d014 discover
./target/release/legion --project piloto/d014 verify
```

On macOS, `legion cycle run` can coordinate Opus and Sonnet through Claude Code on a change spanning multiple files. Legion builds and tests a copy, requests a review, sends failures back to the implementer, and leaves the diff pending your decision. It also supports a single model or a team where OpenCode plans and reviews and either Claude Code or Codex implements. Select the implementer with `--worker claude` or `--worker codex`. [Cycle guide and D-011 through D-013 trials (Spanish)](piloto/CICLO.md)

```sh
./target/release/legion cycle run --help
./target/release/legion --project piloto/ciclo cycle show 3
```

Replace `3` with the ID printed by your own cycle. The `pilot`, `claude-test`, and `delegate` commands each have their own workflow.

### Adapter capabilities · D-019.2

`providers` reads the [Legion adapter contract](crates/legion-protocol/src/providers.rs) without opening projects, starting agents or querying accounts. Use `doctor` to locate installed executables.

```sh
./target/release/legion providers
./target/release/legion providers codex
./target/release/legion providers --role executor
./target/release/legion providers --role tool_coordinator
./target/release/legion providers opencode --check --role chat --model opencode-go/deepseek-v4.1-flash-fast
```

Use `--check` to validate the role, model ID and optional chat effort, then look for the CLI without running it. Add `--host-profile PATH` before `providers` to check the running host’s environment. A result of `located` with `unverified` means Legion found the executable. Account access, model availability and remaining quota are still unknown.

Fixed cycles support `api`, `claude`, `codex` and `opencode` for coordination, execution and review. Native Claude mode remains available. `tool_coordinator` returns an empty list until an adapter passes validation for general coordination through Legion tools. Declared capabilities grant no permissions and do not establish model availability. [IPC and role definitions in Spanish](piloto/IPC.md#capacidades-de-los-adaptadores).

### One agent per project

```sh
./target/release/legion mode direct claude
./target/release/legion mode show
./target/release/legion chat --check
./target/release/legion chat
```

Choose `claude`, `codex`, `antigravity`, `opencode` or `deepseek`. Use `--project /path/to/project` to target a different folder. Legion stores the selection for each project root. Set an agent before starting your first chat. Antigravity uses the `agy` executable. [Antigravity CLI documentation](https://antigravity.google/docs/cli/headless/)

`doctor` reports executable paths without launching the programs. `chat --check` asks the selected CLI for its version. `chat` opens that CLI in the project's directory and your terminal. Legion looks on your PATH and checks known macOS installation locations for Codex, OpenCode, and the Claude Code VS Code extension. Use `chat --bin /absolute/path` to select a trusted executable for that session.

The agent CLI manages its own authentication, permissions, configuration, history, and quota. Direct mode leaves the conversation with that CLI. Legion adds instructions when you configure a native worker. Direct mode runs with the selected CLI's existing permissions and tools, so check those settings before starting. This launcher does not sandbox team processes.

### Project routing · D-019.3

```sh
./target/release/legion mode team --coordinator opencode --worker claude --worker codex --default-worker codex
./target/release/legion mode plan
./target/release/legion providers deepseek --role direct --check
```

`mode plan` previews the saved roles without running any agent. For mixed cycles, a task’s `--worker` overrides the project preference within the allowed team. Without a preference, Legion selects the sole compatible executor or stops for a choice. A missing executable never triggers a provider switch. `--participate` allows the coordinator to execute only when the adapter supports that role. Use `cycle run --participate --worker ID` to let the coordinator execute just that task without changing the saved policy.

`thread send ID "Hello" --provider project` opts into an external turn using the direct agent or team coordinator. Supply `--model` unless a Claude model is saved. Host sessions still require a one-use chat grant. Omitting `--provider` keeps the turn local.

**DeepSeek Harness** is a direct launcher only. With [dsh](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/cli-help.md) configured, select `mode direct deepseek` and use `chat --task "…"`. This runs one headless task in the project using the profile’s permissions and quota. The launcher refuses approval prompts but tools already allowed by the profile may run and modify files. Tested with a simulated CLI.

### Offline handoff demo · D-019.4

Run `./target/debug/legion relay-demo` after a debug build with Git and Node available. The demo fixes the clock fixture once in a temporary directory, reopens SQLite and passes selected summaries between simulated adapters. It checks that the original proposal and evidence remain unchanged and pending human review. The JSON report lists the handoffs and a digest of the review. No account or model is required.

The demo exercises local handoff rules. A separate live cycle verified the OpenCode → Codex → Claude Code route. [Acceptance criteria](piloto/README.md#d-005--la-prueba-de-la-cabra-).

### Live review and provider versions

**D-020.2 · Autonomous goals.** Use `legion /goal "objective"` with an active host, team, file scope and run grant. When checks fail or the automated reviewer requests changes, Legion can ask the original worker to fix one task within the remaining budget. Inspect progress with `/goal status ID` and the final patch with `/goal show ID`. Applying it still requires human approval. [Example and limits](piloto/CICLO.md#d-0202).

**D-020.3 · Recovery and loop detection.** If the host stops during local checks, use `/goal resume ID` to verify the saved edits again. Completed groups stay complete. If a provider may have received a request or the same failure returns after a repair, Legion blocks retries. Inspect the history and use `/goal clear ID` to close the goal.

**D-020.4 · Measuring autonomous goals.** Run `python3 piloto/comparar_ciclos.py` on macOS with cached dependencies to compare the fixed cycle with `/goal`. The [clock benchmark](piloto/CICLO.md#d-0204) uses simulated providers and real Rust checks. It measures calls, payload sizes and local time. A targeted repair can add a coordinator call even when the worker receives less context.

**D-020.5 · Adaptive execution.** Opt in with `--delegation adaptive` on a hosted team run or `/goal`, or set `cycle policy adaptive` for the project. Legion uses a local heuristic to choose the fixed cycle, one autonomous task or a bounded parallel plan. The decision and call limit appear in `history ID`. Use `--delegation propose` to approve the plan before execution. [Routing and limits](piloto/CICLO.md#d-0205).

**D-020.6 · [Active time budget](piloto/CICLO.md#d-0206).** Hosted cycles and `/goal` share one active clock across restarts and coordinator changes. Pauses cost nothing. Set `--time-budget 600` for ten minutes in total and optionally `--subtask-timeout 90` for each parallel group or targeted repair. Parallel workers count once. A crash can charge up to one extra second.

**D-021.1 · [Local files](piloto/ARCHIVOS.md).** The macOS host and CLI support paged directory listings and small UTF-8 documents. Each session needs a ticket for one project root. Saving requires edit access and a matching revision. It leaves the Git index untouched.

**D-021.2 · [Read-only Git](piloto/GIT.md).** On macOS, a separate `--issue-git` ticket grants one session access to one repository. Use `git status` in Legion to inspect the branch, HEAD and both change lists. Compare the working tree with the index using `git diff PATH`, or the index with HEAD using `git diff --staged PATH`. The host reports binary changes separately.

**D-021.3 · [Git actions](piloto/GIT.md#d-0213).** Review `git stage PATH`, `git unstage PATH`, `git commit -m MESSAGE` or `git publish` with a read ticket. Repeat the command with `--confirm HASH` and the matching single-use permission. Changes to the reviewed state invalidate the confirmation. Publishing targets the current branch on origin without force. Tested against a local remote.

**D-021.4 · [Interactive terminal](piloto/TERMINAL.md).** On macOS, `legion terminal` connects to a real PTY with one project-specific `--issue-terminal` ticket. The host supports resizing, interruption and job control. Disconnecting closes the session. The shell runs with your OS permissions and can access files outside the project. The desktop panel is still pending.

**D-021.5 · [Desktop actions](COMPUTER_USE.md#d-0215).** The macOS CLI has separate grants for opening a document and revealing an item in Finder. Use `--dry-run` to validate the target without launching anything. Computer Use runs only against an in-memory clock simulator. It defaults to denial and never captures the screen or sends real input.

**D-022.6 · [SQLite and Codex accounts](piloto/CUOTAS.md#perfiles).** Schema 9 preserves existing instance IDs and creates a local backup before upgrading a versioned catalog. Use `instances register NAME codex --current-account` with an authorized host and `/goal … --quota balanced --codex-profile UUID` to require a specific profile. Managed Codex calls pause if the active account changes or cannot be identified. Tested with simulated accounts.

**D-023.0 · Standalone host.** The macOS diagnostic app bundles only `legion-host`. It runs chat and cycle workers in separate processes using [legion-runtime](crates/legion-runtime/src/lib.rs). [legion-client](crates/legion-client/src/lib.rs) provides local IPC and profile locking. The optional CLI still handles offline administration. Provider tools must be available to the host.

**D-023.1 · [Project concurrency](piloto/IPC.md#concurrencia).** The host bounds concurrent work per project. Provider inspection and Git patch checks release the catalog lock so another project can keep working. The host checks approval and the file base again before applying changes.

**D-024.16 · [Permissions and reconnection](piloto/IPC.md#sesion-persistente).** The macOS diagnostic client can regain control of the same host and resume chat from its cursor. Each grant covers one project and operation for up to 60 seconds. Reconnecting requires fresh proof from the launcher and discards previous grants. Optional background mode extends idle time to five minutes.

**D-024.17 · [Recovering goals](piloto/IPC.md#objetivos-recuperables).** A new client can recover the full task, goal UUID, source thread when present, progress, event cursor and available actions. The host reports which actions the session can perform. Only an active quota schedule has a next check time. Cancelled goals never offer a retry.

**D-024.18 · [Resuming a managed goal](piloto/CUOTAS.md#reanudacion-segura).** Pausing before dispatch authorization preserves the call budget. If Legion cannot reproduce the original memory selection, even an empty one, it pauses before contacting the model. An uncertain dispatch stays charged and cannot replay automatically.

**D-024.19 · [Paged local IPC](piloto/IPC.md#paginas-ipc).** The client can preview and confirm a full prompt across several frames, read and save UTF-8 documents up to 128 KiB, and receive all usage windows in one report. Each attachment is still limited to 8 KiB and the full chat prompt to 32 KiB.

**D-024.20 · [Independent recovery](piloto/IPC.md#recuperacion-independiente).** A damaged patch receipt blocks the pending application in its project. Other projects can still open. If saving the final result fails temporarily, Legion retries the local write using the completed worker’s result. It never repeats the provider call to recover that write.

**D-024.21 · [Chat and instances](piloto/IPC.md#chat-instancias).** When two windows edit a draft, Legion flags a stale save and keeps the newer version. Partial replies stay visible and only completed turns enter future prompts. If a change to an instance succeeds but refreshing the list fails, the client can request the list again without repeating the change.

**D-024.22 · [Project Discovery](piloto/DISCOVERY.md#evidencia).** See which commands contributed passing tests for each component. Legion flags manual commands with unknown scope, excludes skips and expected failures from Python’s `unittest` count, and formats Rust files using each package’s Cargo edition.

**D-024.23 · [Maintenance](piloto/IPC.md#mantenimiento).** An idle host releases the profile when no automatic quota checks are pending. Concurrent backups keep their temporary files separate. If Git has locked the index, Legion returns `git_index_locked` and leaves the lock in place.

**D-024 · [Engine acceptance on macOS](piloto/d024/RESULTADOS.md).** Two temporary Rust projects ran side by side for 50 rounds with simulated providers. The host applied 50 patches exactly once, rejected 49 and cancelled one task while the other project finished. A separate human-approved run applied A once and left B unchanged after rejection. A [live traffic check](piloto/d024/RESULTADOS.md#trafico-real) sampled one low-effort turn each with Codex and OpenCode Go. Only the external clients showed IP sockets during sampling.

**D-024.6 · [Local Legion acceptance](piloto/d024/README.md).** On macOS arm64, scan the Git history with Gitleaks, then run `bash piloto/d024/accept.sh` from the repository root with dependencies cached. The script checks formatting, Clippy, locked builds, all workspace tests including ignored tests, and four acceptance pilots. It uses temporary projects and simulated agents. Set `LEGION_ROUNDS=50` for the extended run.

**D-024.11–13 · Quotas, cancellation and recovery.** Only hosted `/goal` accepts `--quota`. It checks the coordinator, executor and explicit `--agent` slots before planning. Use `--delegation propose`, `auto` or `adaptive` with `/goal`. Reserve `manual` for `cycle run`. When local Ollama unloading is enabled, Legion keeps the lock while requesting model unload on cancellation. A [restored project](piloto/PORTABILIDAD.md) starts with manual delegation until you opt back in with a fresh grant.

**D-022.4 · [Automatic quota management](piloto/CUOTAS.md#automatic).** Opt in per project with `--quota-root` on the host and per goal with `--quota balanced|saving|night`. Legion checks all reported windows before each model call. It can pause and resume from a checkpoint after a restart. Managed goals run their subtasks sequentially and still require approval to apply changes.

**D-022.3 · [Account usage](piloto/CUOTAS.md#usage).** `/usage` reads cached limits for registered instances. Pass the host grant from `--issue-usage` via stdin for cached reads. Use `--issue-usage-refresh` with `--refresh codex`, `opencode` or `claude` to read Codex App Server, OpenCode Go usage or a local Claude status file. Project chat counts stay separate from account limits.

**D-022.2 · [Instance registry](piloto/CUOTAS.md#registro).** Use `instances register`, `list` and `remove` with a project grant from the host. Instances retain their IDs across restarts. Codex aliases using `--config-profile` share a quota reference. Use `--current-account` to distinguish verified accounts. Registration checks local availability without signing in or starting a model.

**D-022.1 · [Quota simulator](piloto/CUOTAS.md).** Run `legion quota-simulate` with a JSON scenario on stdin to test concurrent reservations across five-hour and weekly windows. It uses in-memory SQLite. Live agent calls are still independent of the simulator.

**D-021.6 · [Engine acceptance](piloto/ACEPTACION.md).** A macOS test runs two projects side by side, interrupts a simulated reply and checks recovery without duplicate work. It checks project permissions, Git, terminal access and outbound IP activity without using provider credits.

**D-020.1 · Automatic delegation.** Hosted team cycles start in manual mode. Set `cycle policy propose` to inspect the proposed tasks in `history ID` and authorize them with `cycle continue ID`. Use `--delegation auto` for one run. Legion schedules independent edits concurrently, serializes overlapping files and verifies one combined patch before human approval. The default budget is six model calls including planning and review. [Host commands and offline tests](piloto/CICLO.md#d-0201).

**D-019.7 · Bounded retries.** Team cycles keep the confirmed plan when the executor needs to correct a patch. Malformed plans and edits can be retried within `--attempts`. Quota limits, exhausted context, timeouts, truncated output and malformed reviews stop the cycle. [Live handoff](piloto/CICLO.md#d-0197) from OpenCode Go to Qwen4 after Codex implemented the patch and the host restarted.

**D-019.6 · Switch coordinators before review.** For a hosted team cycle without a separate reviewer, use `cycle pause ID` during execution. Wait for `paused`, then use `cycle switch ID --coordinator claude/sonnet --share-diff` with another eligible team member. Each command needs a fresh host run grant. The replacement reviews the verified diff, task and test summary once. The original plan stays local and applying still requires human approval. [Host workflow](piloto/IPC.md#d-0196).

**D-019.5 · Capability-based handoffs.** The coordinator reviews by default. When it also executes, Legion marks the result as self-review. To request a third team adapter, use `--reviewer adapter/model --share-diff --attempts 1`. For example, with `api` coordinating and both `opencode` and `codex` authorized, select `--worker opencode --reviewer codex/gpt-6-luna --share-diff`. Choose a model available to your account. For OpenCode keep the provider prefix, for example `opencode/opencode-go/deepseek-v4.1-flash-fast`.

The external reviewer receives the objective, the diff with context and the verification summary. The cycle makes a single attempt without automatic provider substitution. Calls may consume quota. Only the user can approve applying the patch. [Full example in Spanish](piloto/CICLO.md#d-0195).

Open **Proveedores** in the macOS diagnostic app or run `legion providers --installed` for local paths and supported roles. **Leer versiones** or `legion providers --versions` invokes each detected CLI with `--version`. Add `--record-versions` to a cycle to log participant versions without paths. **Buscar novedades** asks before querying the public npm registry. It compares stable CLI releases, skips prerelease comparisons and never installs updates. Bundled tools can follow different release schedules.

### Effort per project

Choose **manual** or **automatic** effort. Legion starts in manual mode and uses the profile's levels. Switching modes preserves both sets of settings. Automatic mode initially uses `low,medium,high` for both roles. You can set each scale independently.

Run these examples from the repository root.

```sh
./target/release/legion --project piloto effort auto --levels low,medium,high --executor-levels low,low,medium
./target/release/legion --project piloto effort show
./target/release/legion --project piloto effort preview "Migrate the database without losing data"
```

The preview applies the same local rules as execution without launching an agent or spending quota.

| Task | Example | Main model | Worker |
|---|---|---|---|
| Simple | Fix a typo in the title | low | low |
| Standard | Add a search filter and its tests | medium | low |
| Complex | Migrate the database without losing data | high | medium |

Legion looks for signals such as scope, sensitive changes, and multiple phases in English and Spanish task descriptions. Ambiguous tasks get the middle level. This heuristic runs locally without inspecting the repository or calling a model. It leaves the agent, model, participation settings, and permissions as configured.

- `effort manual` restores the previous manual settings. Use `effort manual --effort high --executor-effort medium` to set both levels, or `effort manual --profile` to return to the profile defaults.
- `effort auto` restores the previous automatic scales. Use `--same-levels` for a shared scale. Set any slot to `default` to leave it to the agent CLI. For example, `--levels default,default,default --executor-levels low,medium,high` tunes only the worker.
- `--effort` and `--executor-effort` override the settings for one invocation of `delegate`, `claude-test`, `chat`, or `effort preview`. Single-model profiles use the main level. Providers may adjust the effective level.
- `delegate` and `claude-test` record their decision in `history ID`. Use a new key to run again after changing the resolved levels. Updating settings alone leaves earlier runs as they are.
- In direct Claude Code mode, `chat --task "Fix the title"` supplies the first message and sets effort for that session. Avoid putting secrets in terminal arguments. Without an initial task, automatic mode leaves the profile levels in place. Subsequent messages go directly to Claude Code.
- Effort selection covers direct Claude Code chat, the native Claude Code pilot, and OpenCode Go → Claude Code delegation. Other direct launchers use their respective CLI settings.

### Claude Code with one or two models

The examples use the `piloto/` project so its settings stay separate from the main Daedalus project. Run them from the repository root.

**One model.** Legion starts Claude Code with the selected model and effort and disables the Agent tool. The automated test disables all tools.

```sh
./target/release/legion --project piloto mode direct claude --model sonnet --effort low
./target/release/legion --project piloto chat
```

**Two models.** Opus coordinates and reviews. Sonnet runs as a native subagent called `legion-executor`. Both share a Claude Code session. The main model can still answer routine questions directly. The role split is a model instruction, and the automated test requires evidence of the handoff. [Claude Code subagents](https://code.claude.com/docs/en/sub-agents)

```sh
./target/release/legion --project piloto mode direct claude --model opus --effort high --executor sonnet --executor-effort medium
./target/release/legion --project piloto mode show
./target/release/legion --project piloto chat
```

- Use `--effort` for the main or only model and `--executor-effort` for the worker. Both are optional. Accepted values are `low`, `medium`, `high`, `xhigh`, and `max`. Claude Code can adjust the level based on model capabilities and account policies. [Claude Code effort settings](https://code.claude.com/docs/en/model-config#adjust-effort-level)
- When you set an explicit level, Legion removes `CLAUDE_CODE_EFFORT_LEVEL` from the child process so it cannot override the two roles. Omit both levels to keep your Claude Code settings.
- Add `--participate` to a two-model profile to ask the main model to help implement the change.
- Run `mode direct claude` without options to restore the stock launcher. Each configuration replaces the previous one for that folder.

**D-001 provider trial.** The selected profile runs on a temporary copy of the bundled clock example. Claude Code receives the example and proposes changes limited to the arguments of `padStart`. A new key uses quota. Reuse a key with the same profile to retrieve the local record. Use the returned ID to inspect the history or graph. [Trial results (Spanish)](piloto/CLAUDE.md)

```sh
./target/release/legion --project piloto claude-test --key duo-01 --effort high --executor-effort medium
./target/release/legion --project piloto history 2
./target/release/legion --project piloto memory 2
```

Replace `2` with the ID Legion prints.

### OpenCode Go delegates to Claude Code

```sh
./target/release/legion mode team --coordinator opencode --worker claude
./target/release/legion delegate --pilot --key reloj-go-01
./target/release/legion history 1
./target/release/legion memory 1
```

Replace `1` with the returned ID. Each new key may use quota in both services. Reusing the key for the same task retrieves the saved result, including failures. Use `--model opencode-go/<model>` to select a model. The default is `opencode-go/deepseek-v4.1-flash`. This workflow sends one assignment to Claude Code per run. Team participation settings determine eligible profiles. This specific workflow always uses Claude Code as the implementer.

For `delegate`, optional `--effort` selects an OpenCode Go variant using `provider/model#variant`. Check that the selected model supports it. `--executor-effort` sets Claude Code effort for that task. These team settings have been tested with simulated CLIs.

The pilot sends the D-001 objective to OpenCode, then passes the objective, assignment, and example function to Claude Code. Legion accepts bounded numeric parameters for `padStart`, verifies the proposal with Node, and records the events and diff in SQLite. The source example stays intact.

For a text-only task without project files, run an invocation like this.

```sh
./target/release/legion delegate --text "Suggest three edge cases for a stopwatch" --key casos-01
```

The CLIs start in temporary directories with restricted tools and use their local sign-ins. Legion saves text output for review. Avoid including secrets. OpenCode may retain an archived session. Each process has a 120-second limit. Use `memory ID --origin Tarea` to inspect the graph for a text task.

### Run the local pilot without model quota

```sh
./target/release/legion pilot --key estreno
./target/release/legion goal list
./target/release/legion history 1
./target/release/legion memory 1 --origin D-001 --depth 3
```

Replace `1` with the ID printed by the pilot. You need Git and Node with its TAP test runner. The pilot uses a temporary copy of the bundled example and a deterministic worker named Cabra, Spanish for goat. It reproduces the failure, proposes a change, runs both tests again, and saves the Git diff, result, and relationships in SQLite. You can run it with any agent selection. [Pilot D-001 (Spanish)](piloto/README.md)

Repeating the same key in the same project retrieves the record. An interrupted run may stay in `running`. Check its history and use a new key for a new run. Patch approval and application are available through the separate `cycle` command.

### Local graph memory · D-016

Legion uses SQLite FTS5 to index relationships from runs and decisions you record explicitly. It searches by word and follows relationships in both directions. Each project has its own graph. This example follows the link from Legion to SQLite.

```sh
./target/release/legion remember Legion stores_data_in SQLite
./target/release/legion remember SQLite rationale "Local operation without a server"
./target/release/legion recall Legion --hops 1
```

- `remember` returns the relationship ID. Recording the same triple again returns the existing ID.
- `recall "query"` returns compact JSON with IDs, timestamps, sources, relationships, targets, and states. Observations retain their run ID and current state. A proposal under review may still be unapplied. Rejected proposals are excluded.
- `--hops 0` limits the search to text matches. The defaults are two hops, twelve relationships, and 2,048 bytes of JSON. Adjust `--limit` and `--bytes` to explore locally. Legion omits entire relationships that exceed the remaining budget.
- `forget ID` removes the relationship from the graph and index. The original run history remains available through `memory RUN_ID`. To correct a decision, remove the old one and record the replacement.
- Add `--recall "query"` to `cycle run` to share matching historical context with the agents in that cycle. Preview it first with `recall "query"`. Legion selects the context again when the cycle starts. The 2,048-byte limit applies to the memory block. Keep secrets out of the graph.

The first open saves a local copy before upgrading schemas 1–10 to schema 11. Projects already verified in schema 10 keep their folder bindings. Older catalogs require one confirmation per project. Failed cycles with recognized Clippy diagnostics add the relative Rust file path and lint identifier to the graph. The full diagnostic remains in local history. Keep a pre-migration copy if you need to use older binaries.

To test with synthetic data, build in release mode and run `python3 piloto/aceptacion_d016.py` from the repository root. It uses two temporary projects and measures seven queries per search term, including CLI startup.

### Portable memory and encrypted backups · D-015

Run `./target/release/legion backup preview` to see what the backup includes. The default covers project memory, configuration and local conversations, including drafts and archived threads. Add `--code` to include Git history and tracked changes. Git and Gitleaks must be on your PATH.

The recovery guide covers key generation, encrypted packages, scheduled backups, and test restores into another folder. **Store the key separately. You need it to open the package.** The active database and its pre-migration copy remain readable on disk. [Recovery guide (Spanish)](piloto/PORTABILIDAD.md)

### Goals and local data

```sh
./target/release/legion goal add "Review duration formatting" --key reloj
./target/release/legion goal list
```

Use `goal pause ID`, `goal resume ID`, and `goal cancel ID` to manage manual goals locally. Use `/goal` for autonomous work with the host.

Legion keeps a portable UUID and verifies the local folder separately. If the folder changes or needs confirmation, stop the host and run `legion backup links`. Use `legion --project PATH backup bind UUID` to confirm the same project, `backup move UUID` with the new path to locate the original, or `backup separate UUID` to start a new project at the old path and keep the original history detached.

History and patches are stored in readable form, so keep secrets out of goals. Use `--db /path/to/legion.sqlite3` to select another database.

| System | Default database |
|---|---|
| macOS | `~/Library/Application Support/Daedalus/legion.sqlite3` |
| Windows (planned) | `%LOCALAPPDATA%\Daedalus\legion.sqlite3` |
| Linux (untested) | `$XDG_DATA_HOME/Daedalus/legion.sqlite3` or `~/.local/share/Daedalus/legion.sqlite3` |

### Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --locked
cargo test --workspace --locked -- --include-ignored --test-threads=1
```

The CLI contract tests use both debug binaries. The final command includes the Node and Git pilot and the macOS isolation tests that use Python 3. These tests run without model calls. Omit `-- --include-ignored --test-threads=1` for the default Rust suite.

## Try the design

1. Open the interactive mockup, enter `/` in chat, and filter for `goal`. Try `/goal Corregir el reloj y verificar el formato 01:05`, then pause and resume the sample goal. [Interactive mockup (Spanish)](Mapa.html)
2. Open **src → duracion.mjs** under **Reloj**. Edit a line, switch to **Brújula**, and return to see the edit preserved.
3. Save with ⌘S or Ctrl+S, return to chat, and open **Git**. The simulation saves to memory. Reloading resets the sample.

## Four principles

1. **Models are replaceable.** The design keeps the project conversation, pending work, and verification history when you change models or coordinators.
2. **Knowledge belongs to the user.** Each project's memory is stored locally. You choose what to correct, export, delete, and share.
3. **Infrastructure is provider-independent.** Legion is designed to manage tasks, Git, memory, permissions, and Computer Use through provider adapters.
4. **The engine can run independently of the interface.** The desktop works without a server. Legion Server is a future option for developers who already run a homelab node around the clock. The desktop requires neither Docker nor K3s. [Legion Server roadmap (Spanish)](PLAN.md#legion-server--homelab-opcional-tras-la-primera-alpha-local)

## Zero telemetry

Daedalus and Legion are designed to keep history and usage counters local and send no usage statistics, installation IDs, or automatic error reports. The external agents you choose receive the data required for their tasks and have their own privacy policies.

To report a bug, include the version, operating system, reproduction steps, and expected behavior. Leave out credentials, personal information, and private code. [Open a public GitHub issue](https://github.com/antoniocab/Daedalus/issues/new)

## Your team, your rules · Planned design

Codex, Claude Code, and OpenCode can each coordinate and review team cycles through their CLI. Legion does not require a separate API key when the CLI already has supported sign-in. Provider access, network requirements, and usage limits still apply. The generic `api` adapter is optional. Check `legion providers --role cycle_coordinator` and `legion mode plan` without calling a model.

- **Coordinate only.** Assign tasks and collect results from other agents.
- **Coordinate and participate.** Also implement, verify, or review part of the work when the coordinator has the necessary capabilities.

The design supports a default per project and an override per task. OpenCode Go → Claude Code is available today through `delegate`. Other handoff combinations are part of the broader design.

## The goat test 🐐

> If the goat serves an LLM, it can join the team.

In the mockup, select **OpenCode Go**, choose **Cabra 🐐**, and enable **Permitir que el coordinador también trabaje** to compare how tasks are assigned. The graph keeps the decisions even after the goat heads back up the mountain. The simulation runs locally without credentials or model calls. [Interactive mockup (Spanish)](Mapa.html)

### Compatible API with local Ollama

The `api` adapter uses [Chat Completions](https://docs.ollama.com/api/openai-compatibility) for persistent chat and fixed cycles. It delivers one final message per request. Models must follow the JSON contract to assign work, suggest edits or review a patch. Legion runs the checks and waits for human approval. The adapter grants no shell or tool access.

Set these variables in the process running the CLI or before starting the host. Replace `<UUID>` with the thread ID. The stop override is specific to this Inkling build, which returned empty text with the default stops. Omit it for other models.

```sh
export LEGION_API_BASE_URL=http://127.0.0.1:11434/v1
unset LEGION_API_KEY_FILE LEGION_API_STOP
export LEGION_LOCAL_TIMEOUT_SECS=600
export LEGION_API_MAX_TOKENS=4096
export LEGION_API_REPORT_USAGE=1
export LEGION_API_STOP='<|content_model_end_sampling|>'
MODEL='hf.co/unsloth/Inkling-2-Mini-GGUF:UD-Q2_K_XL'
./target/release/legion providers api --check
./target/release/legion thread new "Ollama"
./target/release/legion thread send "<UUID>" "6 + 7?" --provider api --model "$MODEL"
```

To reuse the connection, run `legion mode team --coordinator api --participate` and add `--coordinator-model "$MODEL" --worker api --worker-model "$MODEL" --attempts 1` to a [cycle](piloto/CICLO.md). Planning, editing and review are separate requests sharing one account. Omit participation and select a different worker for independent execution.

A local test with Inkling 2 Mini UD-Q2_K_XL used one endpoint for all three roles. Legion verified a one-line Rust correction in a temporary copy and left the original untouched. Repeating the task with the same idempotency key reused the proposal.

The base URL includes the version path. Legion appends `/chat/completions`. HTTP is restricted to loopback. For a remote HTTPS endpoint, optionally set `LEGION_API_KEY_FILE` to an absolute path outside the repository (mode 600 on Unix) containing the bearer token. No key is auto-discovered. The passive check validates configuration only. Remote requests time out after 180 seconds.

**Output budget.** Set `LEGION_API_MAX_TOKENS` to request 1–131072 output tokens per call (default 2048). This changes the Chat Completions budget for chat and all fixed-cycle roles. The server may enforce a smaller limit. The context window must also accommodate the prompt. Set `LEGION_API_REPORT_USAGE=1` to print the input and output counts returned by the provider on stderr in standalone CLI mode.

**Local resource limits.** For loopback endpoints, `LEGION_LOCAL_TIMEOUT_SECS` sets the timeout per request (1–3600 seconds, default 600). Each worker has a one-hour ceiling and hosted cycles also enforce the remaining active budget. A user can run one local API turn or cycle at a time across Legion processes. A second request fails immediately. Other applications and remote APIs are independent.

For Ollama on port 11434 under `/v1`, Legion sends [the unload request](https://docs.ollama.com/faq#how-do-i-keep-a-model-loaded-in-memory-or-make-it-unload-immediately) when a turn or cycle finishes, including ordinary failures, and before switching models. Set `LEGION_OLLAMA_UNLOAD=0` to keep models warm or `1` for another local Ollama port. This affects the model shared with other clients. Forced process termination or an unreachable server can prevent cleanup. Check with `ollama ps`.

### D-013 · Can one model fix pagination?

Legion gave the same model three jobs on a [historical copy of the Rust pilot](https://github.com/antoniocab/Daedalus/tree/df3eb4a/piloto/d013). It planned the fix, edited two files and reviewed the verified diff. All three tests failed at the start. The tests were read-only.

| Model and route | Outcome |
| --- | --- |
| Qwen4-35B-A3B via Ollama on Proxmox | With graph recall, the second attempt passed all three tests and four checks, including Clippy. The cycle took 235 seconds and stopped for human approval. |
| Inkling 2 Mini Q2 via local Ollama | Clippy rejected the first patch. The second attempt was interrupted. |
| Haiku 5.5 via OpenCode Go | Passed on the first attempt in 20 seconds using an experimental CLI build with OpenCode enabled as executor. |

Qwen's first cycle without recall ended on `clippy::manual_is_multiple_of`. On the next run, `--recall paginas` retrieved that diagnostic. The plan cited it, the first edit response failed JSON validation, and the retry used `div_ceil`. Five requests produced 6,073 output tokens in total. The largest used 1,869 of the 4,096 allowed per request. These individual runs cannot establish the effect of recall or a larger budget.

Legion ran on the Mac and reached Ollama through a temporary SSH tunnel. For a similar setup, point `LEGION_API_BASE_URL` at the forwarded loopback port with the `/v1` suffix, set `LEGION_OLLAMA_UNLOAD=1`, unset `LEGION_API_STOP` and use the exact model ID from your server. [Pilot procedure in Spanish](piloto/CICLO.md#d-013).

## What Legion will remember

Ask why the clock format changed. In the planned experience, the graph connects the decision to the 65-second failure, the affected file, the fix, and the tests. You can open the sources and see which revision was verified. When you change providers, Legion can use the saved records to reconstruct the relevant context.

## Project status

The Legion core and CLI work on Apple Silicon Macs. You can try approval-based cycles, Project Discovery, graph memory, and encrypted backups. Windows and Linux still need validation. The full native workspace is planned.

### Legion Host on macOS · D-017.2

The CLI can work with a database that a running host owns. It negotiates access over a private Unix socket to manage goals, read history, search or edit graph memory, and configure agents and effort. The host saves each goal state change and its event in one SQLite transaction.

When the host is offline, the CLI can open the database under a shared lock. While the host holds the exclusive lock, commands that still require offline access, such as `backup list`, return `profile_busy`. For a custom profile, pass `--host-profile PATH` and add `--db FILE` if you selected a different database from the profile default. This option requires a running host.

After [building the debug binaries](#development), run the whole block from the repository root. It creates a temporary profile and a goal without calling a model. The helper exits after a short idle period.

```sh
profile=$(mktemp -d /tmp/legion.XXXXXXXX) &&
  ./target/debug/legion ipc --profile "$profile" &&
  ./target/debug/legion --host-profile "$profile" goal add "Demo" --key demo &&
  ./target/debug/legion --host-profile "$profile" goal list
```

### Local conversations · D-018

With a running host, use `legion --host-profile PATH thread new "Demo"`. Replace ID with the returned UUID without quotes. Keep the same profile and project for each command.

- `thread draft ID "Hello"` saves a draft. `thread send ID` starts a local Cabra simulation and returns a request key. Use `thread stop ID --key UUID` to cancel that turn.
- `thread resume ID --after 0 --limit 100` reads one page. Continue from the last sequence received until you reach `last_seq`. Hosted sends are asynchronous.
- `thread watch ID --after 0` follows the active turn and prints one JSON event per line. Reconnect with the last processed `seq` in place of 0. Closing the reader lets Cabra continue. The reader exits when caught up on an idle thread. [Disconnect walkthrough in Spanish](piloto/IPC.md#streaming-de-chat-local).
- `thread fork ID "Branch"` copies history. `thread archive ID` hides the thread, `thread list --archived` finds it and `thread archive ID --undo` restores it.

Cabra remains the local default. With or without a host, `--history` includes up to 16 KiB of recent context, keeping exchanges intact. The [acceptance tests](tests/contracts/acceptance.rs) restore conversations from an encrypted package and check project isolation. Hosted Claude Code, OpenCode and Codex turns require a one-use ticket and may consume provider quota. Select a model and optionally an effort level. In the CLI, `--history` includes recent exchanges, which may come from another provider in the same thread. Hosted chat keeps attachments local by default. Review the full text with `--share-files --preview`, then send the same turn with `--share-files --confirm-context HASH` and a fresh chat grant. Graph recall with `thread send --recall` requires offline CLI mode. Use `thread` for Legion conversations and `chat` for the provider CLI. Tested with simulated CLIs. See [permissions and examples in Spanish](piloto/IPC.md#turnos-con-proveedores-externos).

**Agent cycles.** A running host requires a [one-use session ticket](piloto/IPC.md#ciclos-de-proyecto) to start or cancel work, approve a proposal, or apply a patch. An interrupted cycle is never relaunched automatically. If a patch has an uncertain outcome, review the files and run [`cycle reconcile ID`](piloto/IPC.md#reconciliacion) on the blocked attempt. Confirmation preserves the working tree and requires Apply permission on a running host. See the [roadmap (Spanish)](PLAN.md#d-0172--operaciones-de-proyecto-en-legion-host).

### AppKit diagnostics

The [diagnostic window (Spanish)](piloto/IPC.md) bundles its own helper. Use it to check the connection and resume a test event stream. Diagnostic permissions cannot authorize a patch.

With Rust and Apple's development tools installed, build the window from the repository root and compare its PID with the CLI output.

```sh
sh apps/macos/Diagnostic/build.sh
open target/DaedalusDiagnostic.app
./target/release/legion ipc
./target/release/legion ipc --check-stream
```

- [Roadmap and architecture (Spanish)](PLAN.md)
- [Computer Use, permissions, and visual tests (Spanish)](COMPUTER_USE.md)
- [Pilot and acceptance criteria (Spanish)](piloto/README.md)
- [Unified desktop mockup in Spanish](Mapa.html#demo) · macOS, Windows, Linux.

## Secret scanning with Gitleaks

Install Gitleaks and enable the local hooks from the repository root once per clone. On macOS, you can install it with `brew install gitleaks`. [Gitleaks](https://github.com/gitleaks/gitleaks)

```sh
git config --local core.hooksPath .githooks
gitleaks git --redact --no-banner --log-opts="--all" .
```

The commit hook scans staged changes. The push hook scans outgoing commits, including the history of new branches. Git stops the operation if the scan fails or detects a secret. Remove the secret from every affected commit before trying again. Revoke or rotate any credential that has already been shared.
