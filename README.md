# Tiramisu

Tiramisu is a CLI osu! warm-up helper for measuring stream speed and consistency.
It is built in Rust with Ratatui and Crossterm.

Building from source requires Rust 1.88 or newer.

## Run From Source

```sh
cargo run --release
```

The release executable is `target/release/tiramisu`.

## Install With Cargo

Install the current local checkout into `~/.cargo/bin`:

```sh
cargo install --path . --locked
```

Then run it from anywhere:

```sh
tiramisu
```

Rebuild and replace the installed executable after updating the source:

```sh
cargo install --path . --locked --force
```

Uninstall Tiramisu:

```sh
cargo uninstall tiramisu
```

You can also do this since it's not on crates.io yet

```sh
cargo install --git https://github.com/asteriau/tiramisu --tag v0.1.0 --locked
```

`~/.cargo/bin` must be included in your `PATH`. For Zsh, add this to `~/.zshrc`
if needed:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
```
