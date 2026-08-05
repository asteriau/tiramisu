# Tiramisu

Tiramisu is a CLI osu! warm-up helper for measuring stream speed and consistency.
It is built in Rust with Ratatui and Crossterm.

## Showcase

<video src="assets/showcase.mp4" controls>
  <a href="assets/showcase.mp4">Video Showcase</a>
</video>

Building from source requires Rust 1.88 or newer.

## Install With Cargo

```sh
cargo install tiramisu
```

Then run it from anywhere:

```sh
tiramisu
```

Uninstall Tiramisu:

```sh
cargo uninstall tiramisu
```

`~/.cargo/bin` must be included in your `PATH`. For Zsh, add this to `~/.zshrc`
if needed:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
```
