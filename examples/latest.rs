//! The latest release of a repository and whether its file downloads and
//! matches SHA256SUMS:
//!
//!   cargo run --example latest -- ThEeLxD192/launcher launcher

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [repo, binary] = args.as_slice() else {
        eprintln!("usage: latest <owner/repo> <binary>");
        std::process::exit(2);
    };
    let asset = release_updater::asset_name(binary);
    match release_updater::latest(repo, &asset) {
        Ok(Some(release)) => {
            println!("{repo}: {} ({asset})", release.version);
            match release_updater::download(&release) {
                Ok(bytes) => println!("downloaded {} bytes, checksum ok", bytes.len()),
                Err(e) => println!("download: {e}"),
            }
        }
        Ok(None) => println!("{repo}: no release with {asset}"),
        Err(e) => {
            eprintln!("{repo}: {e}");
            std::process::exit(1);
        }
    }
}
