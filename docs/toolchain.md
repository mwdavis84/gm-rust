# Build prerequisites

Run commands from the directory containing the workspace [Cargo.toml](../Cargo.toml). Install [Rust via rustup](https://rustup.rs/) and use a current stable compiler with Rust 2024 support. Keep the checked-in Cargo.lock and use `--locked` for reproducible dependency resolution. The first build needs access to the dependencies or a populated Cargo cache.

```sh
rustup update stable
rustc --version
cargo --version
```

| Target | Native tools and runtime |
| --- | --- |
| [Windows](windows.md) | Use the MSVC Rust toolchain and Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK. Install the .NET SDK for the development HTTPS certificate if connecting to GroupMe. |
| [macOS](macos.md) | Install the Xcode Command Line Tools with `xcode-select --install`. Packaging uses the system shell, `install`, `awk` and `plutil`. |
| [Linux](linux.md) | Start with a C/C++ compiler, linker, `pkg-config` and OpenSSL development headers for the default native TLS build. Run the UI in an X11 or Wayland desktop session with graphics drivers and XKB support. |

## Which build should I use?

| Command | Startup behavior |
| --- | --- |
| `cargo run --locked --no-default-features` | Debug with local fixtures, omitting the GroupMe adapter |
| `cargo run --locked -- --local` | Debug with the default dependencies and sign-in disabled |
| `cargo run --locked` | Debug with fixtures and a sign-in option for Windows development |
| `cargo build --locked --release --bin CrabMe` | Standalone signed-out client without fixtures |

To start in light mode, try `cargo run --locked --no-default-features -- --light`. Cargo passes arguments after the standalone `--` to the app. Release builds ignore `--local`, `--preview` and `--bench-ui`.

For development checks, install the optional tools with `rustup component add rustfmt clippy` and follow [Testing and benchmarks](testing.md).
