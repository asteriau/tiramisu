{ pkgs ? import <nixpkgs> {} }:

pkgs.mkShell {
  packages = with pkgs; [
    cargo
    clippy
    rustc
    rustfmt
    cargo-audit
    cargo-deny
  ];

  RUST_BACKTRACE = "1";
}
