# Build (Windows)

Needs: Rust (GNU host), LLVM-MinGW (`x86_64-w64-mingw32-clang` on PATH), and once:

    rustup target add x86_64-pc-windows-gnullvm

Create `.cargo/config.toml` (not in git because the last path is per machine):

    [build]
    target = "x86_64-pc-windows-gnullvm"

    [target.x86_64-pc-windows-gnullvm]
    linker = "x86_64-w64-mingw32-clang"
    rustflags = ["-Ctarget-feature=+crt-static"]

    [target.x86_64-pc-windows-gnu]
    linker = "<rustc --print sysroot>/lib/rustlib/x86_64-pc-windows-gnu/bin/self-contained/x86_64-w64-mingw32-gcc.exe"

Then `cargo build --release`. Output: `target/x86_64-pc-windows-gnullvm/release/CpkDiReport.exe`.

Run from the folder holding `config.toml`: `CpkDiReport ingest --all`, `status`, `verify`.
