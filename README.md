# fledge-plugin-tetris

A fledge plugin

A plugin for [fledge](https://github.com/CorvidLabs/fledge).

## Install

```bash
fledge plugins install 0xLeif/fledge-plugin-tetris
```

## Usage

```bash
fledge myplugin --help
```

## Development

This is a language-agnostic plugin scaffold. To add language tooling:

- **Rust:** `cargo init --bin`, then point `plugin.toml` at `target/release/fledge-myplugin`
- **Bun:** `bun init`, then build to `dist/fledge-myplugin`
- **Go:** `go mod init`, then build to `./fledge-myplugin`

## License

MIT
