# release-updater

Updates a program from its GitHub releases: finds the latest version,
downloads this system's file, checks it against the release's
`SHA256SUMS` and swaps it in place.

Used by [diskmap](https://github.com/ThEeLxD192/diskmap), which updates
itself, and by [bar](https://github.com/ThEeLxD192/bar), which updates
diskmap, launcher, notifications, stickynotes and itself. Their releases
come from [shared-rust-workflows](https://github.com/ThEeLxD192/shared-rust-workflows):
one file per system, `<binary>-x86_64-linux` and
`<binary>-x86_64-windows.exe`, and `SHA256SUMS`.

```rust
let asset = release_updater::asset_name("diskmap");
if let Some(release) = release_updater::check("ThEeLxD192/diskmap", &asset, env!("CARGO_PKG_VERSION"))? {
    // The running program, also on Windows:
    release_updater::install_self(&release)?;
    // Or another program, on Linux:
    release_updater::install_to(&release, &home.join(".local/bin/diskmap"))?;
}
```

Requests to GitHub are anonymous, so 60 an hour from one address.

## Use

Like the other shared crates, by path: clone it next to the program.

```toml
release-updater = { path = "../release-updater" }
```

`cargo run --example latest -- ThEeLxD192/launcher launcher` shows the
latest release and checks that its file downloads and matches.

MIT license.
