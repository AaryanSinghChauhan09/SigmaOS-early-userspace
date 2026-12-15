#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-initramfs-audit — initramfs content checker.
//!
//! Usage:
//!   sigmaos-initramfs-audit <initramfs-image> [more...]
//!   sigmaos-initramfs-audit list <image>   # dump parsed paths
//!
//! Env SIGMAOS_INITRAMFS_DIR overrides search dir for bare names.

use early_userspace as lib;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: sigmaos-initramfs-audit <audit|list> <image>...");
        return ExitCode::from(2);
    }
    match args[1].as_str() {
        "list" | "audit" => {
            let mut bad = false;
            for img in &args[2..] {
                let path = resolve(img);
                match lib::list_image(&path) {
                    Ok(paths) => {
                        println!(
                            "{img}: {} paths, flavor={}",
                            paths.len(),
                            lib::detect_flavor(&paths)
                        );
                        if args[1] == "list" {
                            for p in paths.iter().take(50) {
                                println!("  {p}");
                            }
                        } else {
                            let findings = lib::audit(&paths);
                            for f in &findings {
                                println!("  MISSING {} — {}", f.missing, f.why);
                            }
                            if findings.is_empty() {
                                println!("  OK");
                            } else {
                                bad = true;
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("{img}: {e}");
                        bad = true;
                    }
                }
            }
            if bad {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        _ => {
            eprintln!("usage: sigmaos-initramfs-audit <audit|list> <image>...");
            ExitCode::from(2)
        }
    }
}

fn resolve(name: &str) -> PathBuf {
    let p = PathBuf::from(name);
    if p.exists() {
        return p;
    }
    let dir = std::env::var("SIGMAOS_INITRAMFS_DIR").unwrap_or_else(|_| "/boot".into());
    PathBuf::from(dir).join(name)
}
