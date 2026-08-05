# Tiramisu

Tiramisu is a CLI osu! warm-up helper for measuring stream speed and consistency.
It is built in Rust with Ratatui and Crossterm.

## Showcase

https://github.com/user-attachments/assets/b97771b4-4486-4b26-88a5-d791e418470b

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

## Windows Executable

Download `tiramisu-v*-x86_64-pc-windows-msvc.zip` from the GitHub Releases page,
extract it, and run `tiramisu.exe` from Windows Terminal or PowerShell.
