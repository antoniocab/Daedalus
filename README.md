<p align="center"><img src="apps/desktop/mark-inline.png" width="100" alt="Daedalus"></p>
<h1 align="center">Daedalus</h1>
<p align="center">Work with one coding agent or put several on the same task. Choose who plans, writes code and reviews the patch. You decide what gets applied.</p>

<p align="center">
  <a href="https://github.com/antoniocab/Daedalus/blob/m46/selector/PLAN.md#m46"><img alt="Legion 0.1.0-dev" src="https://img.shields.io/badge/Legion-0.1.0--dev-6554cb"></a>
  <img alt="macOS · Apple silicon" src="https://img.shields.io/badge/macOS-Apple_silicon-374151?logo=apple">
  <a href="docs/legion.md"><img alt="Rust" src="https://img.shields.io/badge/Rust-2024-a44522?logo=rust"></a>
  <a href="#privacy"><img alt="Zero telemetry" src="https://img.shields.io/badge/telemetry-off-167959"></a>
  <a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
</p>

<p align="center">
  <a href="#clone-and-build"><img alt="Build for macOS" src="https://img.shields.io/badge/Build_for_macOS-2563eb?style=for-the-badge&amp;logo=apple"></a>
  <a href="docs/legion.md"><img alt="Legion technical guide" src="https://img.shields.io/badge/Legion_CLI-303846?style=for-the-badge&amp;logo=gnubash&amp;logoColor=white"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.es.md">Español</a> · <a href="#how-legion-works">How it works</a> · <a href="https://github.com/antoniocab/Daedalus/blob/m46/selector/PLAN.md#m46">Roadmap</a> · <a href="https://github.com/antoniocab/Daedalus/issues/new">Report an issue</a>
</p>

<p align="center">
  <a href="docs/images/daedalus-team-en.png"><img src="docs/images/daedalus-team-en.png" width="920" alt="Daedalus team picker with DeepSeek Flash coordinating, GPT-5.4 coding and Claude Sonnet reviewing a pagination fix"></a>
</p>
<p align="center"><sub>M4.6.A preview from the development branch <a href="https://github.com/antoniocab/Daedalus/tree/m46/selector"><code>m46/selector</code></a> with sample data. The controls are in Spanish.</sub></p>

**Development build for Apple silicon Macs.** Daedalus bundles Legion, a local Rust process that manages projects, permissions and agent runs. The macOS app builds from source. Windows and Linux are planned. There is no public alpha download yet.

## Clone and build

Install Git, stable Rust with Cargo, Node.js with npm, and the Xcode Command Line Tools. These commands build the branch shown above. The first build needs a network connection to download dependencies. The app build runs Cargo offline.

```sh
git clone --branch m46/selector https://github.com/antoniocab/Daedalus.git
cd Daedalus
cargo fetch --locked
npm ci --prefix apps/desktop --ignore-scripts --no-audit --no-fund
sh apps/macos/Daedalus/build.sh
open target/Daedalus.app
```

The build script signs the app locally. Quit Daedalus before rebuilding. If a CLI is missing when you launch from Finder, quit the app and run `./target/Daedalus.app/Contents/MacOS/Daedalus` from the shell where the CLI works.

**Try it without an account.** Open a trusted folder with **⌘O**, start a chat with **⌘N** and choose **Ensayo local** in `/model`. Cabra echoes your message locally. For a reproducible coding exercise with a failing test, run the [offline CLI pilot](docs/legion.md#run-the-local-pilot-without-model-quota).

## What you can do

| Task | Where to start |
| --- | --- |
| Ask a single model | `/model` selects a model. Open **Contexto** to include earlier turns, files or project decisions. |
| Assemble a team | `/agents` assigns a coordinator, executor and reviewer. Reuse a model across roles or mix providers. Set effort per role where supported. |
| Run a bounded task | `/goal` lets you review the file scope, attempts and call budget before starting. |
| Check availability | `/providers` shows detected tools. `/usage` shows account windows and reset times when available. Detection alone does not verify a login. |
| Edit and test | Open a file in **Archivos**, save with **⌘S** or start a shell with `/terminal`. Each project has its own tab. |
| Keep decisions | Save a decision in **Memoria del proyecto**, then choose what to retain when deleting the conversation. |
| Test Computer Use | `/clock` runs a permissioned check against the bundled demo clocks. [Scope and permissions](COMPUTER_USE.md) |

## From a task to a commit

1. **Connect your tools.** Sign in to Codex, Claude Code or OpenCode through its own CLI. A supported CLI session can coordinate work without a separate API key. An [OpenAI-compatible endpoint or local Ollama](docs/legion.md#compatible-api-with-local-ollama) is optional.
2. **Choose who does the work.** In **Equipo**, let the coordinator delegate only or also implement changes. For the example above, try `/goal Fix duplicate messages across history pages and add a regression test`. Select the implementation and test files in your own project.
3. **Review the proposal.** Check the diff and the tests Legion ran. Approval and application are separate actions. If an interrupted patch leaves unexpected edits, **Revisar recuperación** lets you close the attempt while keeping the files on disk.
4. **Commit what you want.** Open `/git`, inspect each file, stage only the intended changes and commit. Pushing to the current branch on `origin` requires a separate confirmation.

<p align="center">
  <a href="docs/images/daedalus-git-en.png"><img src="docs/images/daedalus-git-en.png" width="900" alt="Git view showing a two-field pagination cursor in history.rs and two files waiting to be staged"></a>
</p>

## How Legion works

Daedalus keeps the conversation and project state in a local profile. Legion hands each role its task, checks the proposed patch in an isolated workspace and reports the result. The diagram distinguishes the current controlled workflow from planned native sessions and experimental tool use over an API.

<p align="center">
  <a href="docs/architecture/daedalus-legion-en.png"><img src="docs/architecture/daedalus-legion-en.png" width="610" alt="Legion coordinates agents, runs checks and presents the patch for human approval. Controlled execution is available, native sessions are planned and API tools are experimental."></a>
</p>

> 🐐 If the goat serves an LLM, it can join the team.

## Four principles

1. **Models are replaceable.** The design keeps the project conversation, pending work, and verification history when you change models or coordinators.
2. **Knowledge belongs to the user.** Each project's memory is stored locally. You choose what to correct, export, delete, and share.
3. **Infrastructure is provider-independent.** Legion is designed to manage tasks, Git, memory, permissions, and Computer Use through provider adapters.
4. **The engine can run independently of the interface.** The desktop works without a server. Legion Server is a future option for developers who already run a homelab node around the clock. The desktop requires neither Docker nor K3s. [Legion Server roadmap (Spanish)](PLAN.md#legion-server--homelab-opcional-tras-m46-y-la-primera-alpha-local)

## Privacy

**Zero telemetry.** Daedalus and Legion send no usage analytics, installation identifiers or automatic crash reports. External providers receive the messages and context you send them. Their own policies and quotas apply. Review attachments before sharing them.

The desktop profile lives at `~/Library/Application Support/Daedalus/desktop`, separately from the CLI profile. [Encrypted backups](piloto/PORTABILIDAD.md) can include conversations, memory and configuration. Store the key separately and test a restore. Deleting a local chat leaves previous backups and provider histories intact.

## Roadmap

| Stage | Scope |
| --- | --- |
| Available from source | macOS workspace, persistent chat, team cycles, Git, terminal, graph memory and patch recovery. |
| [M4.6](https://github.com/antoniocab/Daedalus/blob/m46/selector/PLAN.md#m46-estabilidad) | Improve startup, project checks, failure diagnosis and handoffs. Complete a change to Daedalus from within the app. |
| Planned | Independent `/audit` mode, native agent sessions and Windows and Linux desktop adapters. |
| After the local alpha | Optional Legion Server for self-hosting and MCP clients. Hybrid synchronization follows later. |

## Development

[Legion CLI guide](docs/legion.md) · [Build and test](docs/legion.md#development) · [Desktop guide (Spanish)](apps/desktop/README.md) · [Full plan (Spanish)](https://github.com/antoniocab/Daedalus/blob/m46/selector/PLAN.md)

Enable [Gitleaks](docs/legion.md#secret-scanning-with-gitleaks) before your first commit. When [reporting a bug](https://github.com/antoniocab/Daedalus/issues/new), include the revision, macOS version, steps to reproduce and expected behavior. Remove credentials, private paths and project content.

## Author and license

Daedalus © 2026 [Antonio Cabrera](https://github.com/antoniocab). Distributed under the [MIT license](LICENSE).
