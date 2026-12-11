<p align="center">
  <img src="app/assets/icon.png" width="128" alt="Cicerone logo">
</p>

<h1 align="center">Cicerone</h1>

Cicerone turns a pull request into a guided review. An agent groups and orders the diff into sections that explain why before what; you read every changed line exactly once, tick it off, and ask questions of the same agent session that wrote the guide.

It works with GitHub and Azure DevOps pull requests, runs on macOS, and uses only CLIs already installed and signed in on your Mac: no API keys and no hosted service.

## Requirements

- macOS 13 or later
- [Node](https://nodejs.org) 22 or later, with `corepack`
- [Rust](https://rustup.rs) installed with `rustup` (`app/rust-toolchain.toml` picks the version)
- `git`
- [`gh`](https://cli.github.com), signed in (`gh auth login`)
- [`claude`](https://docs.claude.com/en/docs/claude-code) or [`codex`](https://github.com/openai/codex), signed in
- Optional: [`acli`](https://developer.atlassian.com/cloud/acli/) for Jira tickets, and [`az`](https://learn.microsoft.com/cli/azure/install-azure-cli) with the `azure-devops` extension for Azure DevOps pull requests

## Install

```sh
git clone https://github.com/raininglemons/cicerone.git
cd cicerone
corepack enable
yarn install --immutable
yarn open
```

`yarn open` builds `Cicerone.app` the first time, with the core bundled inside it, and opens it. After that it opens the existing build; run `yarn app:bundle` to rebuild after pulling changes.

The app is built into `~/.cargo-target/cicerone/release/Cicerone.app` (or `$CARGO_TARGET_DIR`). Drag it into Applications to keep it in the Dock.

On first launch the setup check lists any tool that is missing or signed out, with the command to fix it.

## Development

The product spec is [docs/spec.md](./docs/spec.md). [CLAUDE.md](./CLAUDE.md) lists the layout, the commands and the rules; `yarn gate` runs every check.

## Licence

[MIT](./LICENSE)
