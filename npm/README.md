# ChronoGrid

ChronoGrid is a keyboard-driven terminal application. Install its platform binary through npm:

```sh
npm install -g chronogrid
chronogrid
chronogrid --demo
```

Node.js 18 or newer is required. Rust is not required to install or run published binaries. The npm packages provide binaries for Linux x64/arm64, macOS x64/arm64, and Windows x64. Linux binaries require glibc; Alpine/musl is not supported by these prebuilt packages.

Keep npm optional dependencies enabled. The launcher inherits your terminal, forwards arguments, and starts the matching binary without running a download/install script. `--demo` never executes sample commands. Live mode requires access to the operating system's schedulers.

This project directory contains the launcher and release packaging. Platform binaries are produced by the GitHub Actions release workflow and published as optional npm packages.
