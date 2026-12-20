// Copyright (c) 2026 VERA20K contributors.
// SPDX-License-Identifier: GPL-3.0-only
// Additional GPLv3 Section 7 terms apply where applicable; see LEGAL.md.

//! Self-contained entry point for a packaged single-player mission.

#![cfg_attr(windows, windows_subsystem = "windows")]

use anyhow::Result;
use std::process::ExitCode;

#[cfg(windows)]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> Result<ExitCode> {
    // SAFETY: no workers or other threads have started. An inherited launcher
    // override must not replace this game's configured resource directory.
    unsafe {
        vera20k::util::launch_ticket::take_from_env();
        std::env::remove_var("VERA20K_GAME_DIR");
    }
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let interactive = args.is_empty();
    if interactive {
        vera20k::app::system_dialog::enable_fatal_messages();
        vera20k::i18n::init(None, None);
    }
    let result = vera20k::entry::mission::run(args);
    if interactive && let Err(error) = &result {
        vera20k::app::system_dialog::report_startup_failure(error);
    }
    Ok(ExitCode::from(u8::try_from(result?)?))
}
