# editor's dev environment. The toolchain (rust 1.99.1 from devenv-fleet's
# pins), mold, cargo-hakari, cargo-rail and prek come from devenv-fleet's
# `rust` module, and `dx` from its `dioxus` module (devenv.yaml). This file
# adds what the workspace links against and runs: the native GUI stack the
# playground's desktop feature needs, the Blitz font and CSS build deps, and
# the tools the justfile calls.
{ pkgs, lib, ... }:
let
  # The Dioxus desktop (webview) build links the GTK/WebKit stack even in
  # unit tests. Without these `cargo test` fails at link time with
  # `unable to find library -lxdo`.
  linux = with pkgs; lib.optionals stdenv.isLinux [
    xdotool # libxdo, the one the linker names first
    webkitgtk_4_1
    gtk3
    libsoup_3
    glib
    cairo
    pango
    gdk-pixbuf
    atk
    harfbuzz
    dbus
    libappindicator-gtk3
    libayatana-appindicator
    # winit (Blitz's window shell) dlopens these at run time. Without them a
    # Wayland session fails with `NoWaylandLib`, and the window never opens.
    wayland
    libxkbcommon
    libglvnd
    vulkan-loader
    xorg.libX11
    xorg.libxcb
    # Blitz's system fonts (fontique) link fontconfig: a native test binary
    # needs it at run time.
    fontconfig
  ];
  common = with pkgs; [
    # Stylo's native build script generates Rust from Python.
    python3
    openssl
    zlib
  ];
in
{
  packages = common ++ linux;

  # Point the loader at the libraries the linker found, so a desktop test
  # binary can also run from this shell.
  env.LD_LIBRARY_PATH = lib.makeLibraryPath (common ++ linux ++ [ pkgs.stdenv.cc.cc.lib ]);
}
