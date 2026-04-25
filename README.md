# fledge-plugin-tetris

Classic tetris in your terminal — for when the build is taking a long minute.

A plugin for [fledge](https://github.com/CorvidLabs/fledge).

## Install

```bash
fledge plugins install 0xLeif/fledge-plugin-tetris
```

## Usage

```bash
fledge tetris
```

### Controls

- `←` / `→` — move
- `↓` — soft drop
- `space` — hard drop
- `↑` or `x` — rotate clockwise
- `z` — rotate counter-clockwise
- `p` — pause
- `q` or `Esc` — quit

High score is saved at `$FLEDGE_PLUGIN_DIR/state.json` (or `~/.fledge/plugins/fledge-plugin-tetris/` when run standalone).

## License

MIT
