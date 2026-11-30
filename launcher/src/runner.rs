use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use crate::config::LauncherConfig;

// Embedded Python runtime scripts
pub const SCRIPT_PREPARE: &str = include_str!("../../scripts/prepare.py");
pub const SCRIPT_LINK_LIBC: &str = include_str!("../../scripts/link_libc.py");
pub const SCRIPT_LINK_MODULES: &str = include_str!("../../scripts/link_modules.py");
pub const SCRIPT_CONTENT_PROFILE: &str = include_str!("../../scripts/content_profile.py");
pub const SCRIPT_LAUNCH_ENV: &str = include_str!("../../scripts/launch_env.py");
pub const SCRIPT_PATCHES: &str = include_str!("../../scripts/patches.py");
pub const SCRIPT_MODS: &str = include_str!("../../scripts/mods.py");
pub const SCRIPT_GRAPHICS_OPTIONS: &str = include_str!("../../scripts/graphics_options.py");
pub const SCRIPT_SAVE_BACKUP: &str = include_str!("../../scripts/save_backup.py");
pub const SCRIPT_AUTO_TUNE: &str = include_str!("../../scripts/auto_tune.py");
pub const SCRIPT_FIND_GAME: &str = include_str!("../../scripts/find_game.py");

// Embedded XML Patches
pub const PATCH_GOW3_XML: &str = include_str!("../../patches/God_of_War_III_Remastered.xml");

/// Ensures that embedded scripts and patches are unpacked into `.runtime`
/// if external directories are missing or need refreshing.
pub fn ensure_runtime_assets(base_dir: &Path) -> Result<(PathBuf, PathBuf), String> {
    let runtime_dir = base_dir.join(".runtime");
    let scripts_dir = runtime_dir.join("scripts");
    let patches_dir = runtime_dir.join("patches");

    fs::create_dir_all(&scripts_dir)
        .map_err(|e| format!("Failed to create runtime scripts dir: {}", e))?;
    fs::create_dir_all(&patches_dir)
        .map_err(|e| format!("Failed to create runtime patches dir: {}", e))?;

    let scripts: &[(&str, &str)] = &[
        ("prepare.py", SCRIPT_PREPARE),
        ("link_libc.py", SCRIPT_LINK_LIBC),
        ("link_modules.py", SCRIPT_LINK_MODULES),
        ("content_profile.py", SCRIPT_CONTENT_PROFILE),
        ("launch_env.py", SCRIPT_LAUNCH_ENV),
        ("patches.py", SCRIPT_PATCHES),
        ("mods.py", SCRIPT_MODS),
        ("graphics_options.py", SCRIPT_GRAPHICS_OPTIONS),
        ("save_backup.py", SCRIPT_SAVE_BACKUP),
        ("auto_tune.py", SCRIPT_AUTO_TUNE),
        ("find_game.py", SCRIPT_FIND_GAME),
    ];

    for (name, content) in scripts {
        let dest = scripts_dir.join(name);
        let need_write = if let Ok(meta) = fs::metadata(&dest) {
            meta.len() != content.len() as u64
        } else {
            true
        };
        if need_write {
            let _ = fs::write(&dest, content);
        }
    }

    let patch_xml = patches_dir.join("God_of_War_III_Remastered.xml");
    let need_write_patch = if let Ok(meta) = fs::metadata(&patch_xml) {
        meta.len() != PATCH_GOW3_XML.len() as u64
    } else {
        true
    };
    if need_write_patch {
        let _ = fs::write(&patch_xml, PATCH_GOW3_XML);
    }

    ensure_game_icon_bmp(base_dir);

    Ok((scripts_dir, patches_dir))
}

/// Ensures gow3.bmp is available for SDL3 window icon loading.
pub fn ensure_game_icon_bmp(base_dir: &Path) {
    let bmp_path = base_dir.join("gow3.bmp");
    if !bmp_path.is_file() {
        let png_path = base_dir.join("gow3.png");
        let img = if png_path.is_file() {
            image::open(&png_path).ok()
        } else {
            image::load_from_memory(include_bytes!("../../gow3.png")).ok()
        };
        if let Some(img) = img {
            let _ = img.save_with_format(&bmp_path, image::ImageFormat::Bmp);
        }
    }
}

/// Finds an available Python 3 interpreter (checking local runtime bundle first, then system PATH)
pub fn find_python(base_dir: &Path) -> Result<String, String> {
    // 1. Check local runtime python folder (.runtime/python/python.exe or bin/python3)
    let candidates = [
        base_dir.join(".runtime/python/python.exe"),
        base_dir.join(".runtime/python/python"),
        base_dir.join(".runtime/python/bin/python3"),
        base_dir.join(".runtime/python/bin/python"),
        base_dir.join("python/python.exe"),
    ];
    for p in &candidates {
        if p.is_file() {
            if let Ok(out) = Command::new(p).arg("--version").output() {
                if out.status.success() {
                    return Ok(p.to_string_lossy().to_string());
                }
            }
        }
    }

    // 2. Check system-wide Python
    for cmd in &["python3", "python", "py"] {
        if let Ok(out) = Command::new(cmd).arg("--version").output() {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let stderr = String::from_utf8_lossy(&out.stderr);
                let combined = format!("{} {}", stdout, stderr);
                if combined.contains("Python 3.") {
                    return Ok(cmd.to_string());
                }
            }
        }
    }

    Err("Python 3 bulunamadı. Lütfen taşınabilir Python paketini indirin veya sisteminize kurun.".to_string())
}

/// Automatically downloads and configures official portable Python 3 runtime into `.runtime/python`
pub fn download_portable_python(base_dir: &Path) -> Result<String, String> {
    let runtime_dir = base_dir.join(".runtime");
    let python_dir = runtime_dir.join("python");
    let _ = fs::create_dir_all(&python_dir);

    crate::log_info!("Starting portable Python download to {}...", python_dir.display());

    #[cfg(target_os = "windows")]
    {
        let ps_code = format!(
            r#"
            $ProgressPreference = 'SilentlyContinue';
            [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;
            $url = 'https://www.python.org/ftp/python/3.11.9/python-3.11.9-embed-amd64.zip';
            $zip = Join-Path $env:TEMP 'gow3_python_embed.zip';
            $dest = '{python_dest}';
            if (Test-Path $zip) {{ Remove-Item $zip -Force }};
            Write-Host 'Downloading Python 3.11 embed package...';
            try {{
                (New-Object System.Net.WebClient).DownloadFile($url, $zip);
            }} catch {{
                Write-Error "Python download failed: $_";
                exit 2;
            }}
            if (!(Test-Path $dest)) {{ New-Item -ItemType Directory -Path $dest -Force | Out-Null }};
            Write-Host 'Extracting Python archive...';
            try {{
                Expand-Archive -Path $zip -DestinationPath $dest -Force;
            }} catch {{
                Write-Error "Python extract failed: $_";
                exit 3;
            }}
            Remove-Item $zip -Force;
            "#,
            python_dest = python_dir.to_string_lossy().replace('\'', "''")
        );

        let output = Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_code])
            .output()
            .map_err(|e| {
                let msg = format!("PowerShell ile Python indirme komutu çalıştırılamadı: {}", e);
                crate::log_error!("{}", msg);
                msg
            })?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        crate::log_info!("PowerShell Python download output: {}\nErrors: {}", stdout, stderr);

        if !output.status.success() {
            let msg = format!(
                "PowerShell üzerinden Python 3 indirilemedi (Kod {:?})\nDetay:\n{}\n{}",
                output.status.code(),
                stdout.trim(),
                stderr.trim()
            );
            crate::log_error!("{}", msg);
            return Err(msg);
        }

        // Configure python311._pth to enable import site and recognize scripts directory
        let pth_file = python_dir.join("python311._pth");
        let pth_content = "python311.zip\n.\n..\n..\\scripts\n..\\..\\scripts\nimport site\n";
        let _ = fs::write(pth_file, pth_content);
    }

    #[cfg(not(target_os = "windows"))]
    {
        // On Linux / macOS fallback: if curl and unzip exist, download embed (usable with wine or testing)
        let zip_path = runtime_dir.join("python_embed.zip");
        let curl_res = Command::new("curl")
            .args([
                "-sL",
                "https://www.python.org/ftp/python/3.11.9/python-3.11.9-embed-amd64.zip",
                "-o",
                &zip_path.to_string_lossy(),
            ])
            .output();

        match curl_res {
            Ok(output) if output.status.success() => {
                let _ = Command::new("unzip")
                    .args(["-o", "-q", &zip_path.to_string_lossy(), "-d", &python_dir.to_string_lossy()])
                    .status();
                let _ = fs::remove_file(&zip_path);

                let pth_file = python_dir.join("python311._pth");
                let pth_content = "python311.zip\n.\n..\nimport site\n";
                let _ = fs::write(pth_file, pth_content);
            }
            Ok(output) => {
                let err = String::from_utf8_lossy(&output.stderr);
                crate::log_warn!("curl failed to download python embed: {}", err);
            }
            Err(e) => {
                crate::log_warn!("curl not found: {}", e);
            }
        }
    }

    match find_python(base_dir) {
        Ok(p) => {
            crate::log_info!("Python interpreter verified: {}", p);
            Ok(p)
        }
        Err(e) => {
            let msg = format!("Python 3 doğrulanamadı: {}", e);
            crate::log_error!("{}", msg);
            Err(msg)
        }
    }
}

/// Ensures Python 3 is available, automatically downloading portable package if missing
pub fn ensure_python(base_dir: &Path) -> Result<String, String> {
    if let Ok(py) = find_python(base_dir) {
        return Ok(py);
    }
    download_portable_python(base_dir)
}

pub fn find_game_engine(base_dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let probe_candidates = [
        base_dir.join("bin/spartanport-probe.exe"),
        base_dir.join("bin/gow3-probe.exe"),
        base_dir.join("out/spartanport-probe.exe"),
        base_dir.join("out/gow3-probe.exe"),
        base_dir.join("spartanport-probe.exe"),
        base_dir.join("gow3-probe.exe"),
        base_dir.join("bin/gow3.exe"),
        base_dir.join("gow3.exe"),
        base_dir.join("God of War III.exe"),
    ];

    #[cfg(not(target_os = "windows"))]
    let probe_candidates = [
        base_dir.join("bin/spartanport-probe"),
        base_dir.join("bin/gow3-probe"),
        base_dir.join("out/spartanport-probe"),
        base_dir.join("out/gow3-probe"),
        base_dir.join("spartanport-probe"),
        base_dir.join("gow3-probe"),
    ];

    probe_candidates.into_iter().find(|p| p.is_file())
}

/// Resolves a safe, space-free path for libgow3input.so.
/// Linux glibc ld.so cannot parse spaces in LD_PRELOAD, so if the workspace path
/// contains spaces (e.g. 'GOW3 Emu Linux'), we mirror the library into a space-free directory.
pub fn ensure_safe_preload_lib(base_dir: &Path) -> Option<PathBuf> {
    let input_lib = base_dir.join("bin/lib/libgow3input.so");
    if !input_lib.is_file() {
        return None;
    }

    let orig_str = input_lib.to_string_lossy();
    if !orig_str.contains(' ') {
        return Some(input_lib);
    }

    let candidate_dirs = [
        std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from),
        Some(PathBuf::from("/tmp")),
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/gow3")),
    ];

    for dir in candidate_dirs.into_iter().flatten() {
        if !dir.to_string_lossy().contains(' ') {
            let _ = fs::create_dir_all(&dir);
            let safe_target = dir.join("gow3_libinput.so");
            let _ = fs::remove_file(&safe_target);
            if fs::copy(&input_lib, &safe_target).is_ok() {
                return Some(safe_target);
            }
            #[cfg(unix)]
            if std::os::unix::fs::symlink(&input_lib, &safe_target).is_ok() {
                return Some(safe_target);
            }
        }
    }

    Some(input_lib)
}

#[allow(dead_code)]
fn find_file_recursive(dir: &Path, filename: &str) -> Option<PathBuf> {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.file_name().map_or(false, |n| n == filename) {
                return Some(path);
            } else if path.is_dir() {
                if let Ok(ft) = entry.file_type() {
                    if ft.is_dir() && !ft.is_symlink() {
                        if let Some(found) = find_file_recursive(&path, filename) {
                            return Some(found);
                        }
                    }
                }
            }
        }
    }
    None
}

fn collect_xml_files(dir: &Path, xml_paths: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(ext) = path.extension() {
                    if ext.eq_ignore_ascii_case("xml") {
                        xml_paths.push(path);
                    }
                }
            } else if path.is_dir() {
                collect_xml_files(&path, xml_paths);
            }
        }
    }
}

pub fn build_rust_mod_overlay(
    game_dir: &Path,
    out_dir: &Path,
    mods_dir: &Path,
    config: &LauncherConfig,
) -> Option<PathBuf> {
    if !game_dir.is_dir() || !mods_dir.is_dir() {
        return None;
    }

    let mut enabled_mods = Vec::new();
    if let Ok(entries) = fs::read_dir(mods_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.')
                || name.eq_ignore_ascii_case("gow3-windows")
                || name.eq_ignore_ascii_case("gow3-linux")
                || path.join("run.py").is_file()
            {
                continue;
            }
            if !config.disabled_mods.contains(&name) {
                enabled_mods.push((name, path));
            }
        }
    }

    if enabled_mods.is_empty() {
        return None;
    }

    enabled_mods.sort_by(|a, b| a.0.cmp(&b.0));

    let overlay_dir = out_dir.join("mod-game-rust-overlay");
    let _ = fs::remove_dir_all(&overlay_dir);
    if fs::create_dir_all(&overlay_dir).is_err() {
        return None;
    }

    fn link_or_copy_dir(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        {
            if std::os::unix::fs::symlink(target, link).is_ok() {
                return true;
            }
        }
        #[cfg(windows)]
        {
            if std::os::windows::fs::symlink_dir(target, link).is_ok() {
                return true;
            }
            use std::os::windows::process::CommandExt;
            let status = Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .status();
            if let Ok(st) = status {
                if st.success() && link.is_dir() {
                    return true;
                }
            }
        }

        // Fallback: create directory and link/copy contents
        if fs::create_dir_all(link).is_ok() {
            if let Ok(entries) = fs::read_dir(target) {
                for entry in entries.flatten() {
                    let entry_target = entry.path();
                    let entry_link = link.join(entry.file_name());
                    if entry_target.is_dir() {
                        let _ = link_or_copy_dir(&entry_target, &entry_link);
                    } else {
                        let _ = link_or_copy_file(&entry_target, &entry_link);
                    }
                }
                return true;
            }
        }
        false
    }

    fn link_or_copy_file(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        {
            if std::os::unix::fs::symlink(target, link).is_ok() {
                return true;
            }
        }
        if fs::hard_link(target, link).is_ok() {
            return true;
        }
        fs::copy(target, link).is_ok()
    }

    // Link or copy base game root entries into overlay
    if let Ok(entries) = fs::read_dir(game_dir) {
        for entry in entries.flatten() {
            let target = entry.path();
            let link = overlay_dir.join(entry.file_name());
            if target.is_dir() {
                let _ = link_or_copy_dir(&target, &link);
            } else {
                let _ = link_or_copy_file(&target, &link);
            }
        }
    }

    fn find_content_root(mod_path: &Path) -> Option<PathBuf> {
        let candidates = [
            mod_path.join("dvdroot_ps4"),
            mod_path.join("app0/dvdroot_ps4"),
            mod_path.join("Game/EXEC"),
            mod_path.join("EXEC"),
        ];
        for c in candidates {
            if c.is_dir() {
                return Some(c);
            }
        }
        None
    }

    fn apply_mod_dir(src: &Path, dst: &Path, base_game_src: &Path, count: &mut usize) {
        if let Ok(entries) = fs::read_dir(src) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name();
                let dest_path = dst.join(&name);
                let base_child = base_game_src.join(&name);

                if path.is_dir() {
                    let is_link = dest_path.is_symlink();
                    if is_link {
                        let _ = fs::remove_file(&dest_path);
                        #[cfg(windows)]
                        let _ = fs::remove_dir(&dest_path);
                        let _ = fs::create_dir_all(&dest_path);
                        if base_child.is_dir() {
                            if let Ok(base_entries) = fs::read_dir(&base_child) {
                                for be in base_entries.flatten() {
                                    let bet = be.path();
                                    let bel = dest_path.join(be.file_name());
                                    if bet.is_dir() {
                                        let _ = link_or_copy_dir(&bet, &bel);
                                    } else {
                                        let _ = link_or_copy_file(&bet, &bel);
                                    }
                                }
                            }
                        }
                    } else if !dest_path.is_dir() {
                        let _ = fs::create_dir_all(&dest_path);
                    }

                    apply_mod_dir(&path, &dest_path, &base_child, count);
                } else if path.is_file() {
                    if path.extension().map(|e| e.eq_ignore_ascii_case("xml")).unwrap_or(false) {
                        continue;
                    }
                    if dest_path.is_symlink() || dest_path.is_file() {
                        let _ = fs::remove_file(&dest_path);
                    }
                    if fs::copy(&path, &dest_path).is_ok() {
                        *count += 1;
                    }
                }
            }
        }
    }

    let mut applied = 0;
    for (_name, path) in enabled_mods {
        if let Some(root) = find_content_root(&path) {
            apply_mod_dir(&root, &overlay_dir, game_dir, &mut applied);
        }
    }

    // Safety validation: Ensure eboot.bin and EXEC directory are present in overlay.
    // If missing, NEVER return a broken directory to avoid black screen on game launch!
    if !overlay_dir.join("eboot.bin").is_file() || !overlay_dir.join("EXEC").is_dir() {
        crate::log_error!(
            "Rust mod overlay validation failed (missing eboot.bin or EXEC). Falling back to original game_dir."
        );
        let _ = fs::remove_dir_all(&overlay_dir);
        return None;
    }

    if applied > 0 {
        crate::log_info!("Rust mod overlay successfully built with {} modified files", applied);
        Some(overlay_dir)
    } else {
        None
    }
}

#[allow(dead_code)]
pub fn download_windows_engine(base_dir: &Path, is_alternative: bool) -> Result<String, String> {
    let dest_bin = base_dir.join("bin");
    let _ = fs::create_dir_all(&dest_bin);

    #[cfg(target_os = "windows")]
    {
        crate::log_info!("Starting Windows engine download to {} (Alternative mode: {})...", dest_bin.display(), is_alternative);
        let urls = if is_alternative {
            [
                "https://github.com/FelipePrado0/SpartanPort/releases/download/windows-v3.2.1/spartanport-windows.zip",
                "https://github.com/FelipePrado0/gow3_pc/releases/download/windows-v3.2.1/spartanport-windows.zip",
            ]
        } else {
            [
                "https://github.com/FelipePrado0/gow3_pc/releases/download/windows-v3.2.1/spartanport-windows.zip",
                "https://github.com/FelipePrado0/SpartanPort/releases/download/windows-v3.2.1/spartanport-windows.zip",
            ]
        };

        let primary_url = urls[0];
        let secondary_url = urls[1];

        let ps_code = format!(
            r#"
            $ProgressPreference = 'SilentlyContinue';
            [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 -bor [Net.SecurityProtocolType]::Tls13;
            $url1 = '{url1}';
            $url2 = '{url2}';
            $zip = Join-Path $env:TEMP 'gow3_win_download.zip';
            $tempDir = Join-Path $env:TEMP 'gow3_win_extracted';
            if (Test-Path $tempDir) {{ Remove-Item $tempDir -Recurse -Force }};
            if (Test-Path $zip) {{ Remove-Item $zip -Force }};
            Write-Host 'Downloading Windows engine package (~144MB)...';
            $wc = New-Object System.Net.WebClient;
            $wc.Headers.Add('User-Agent', 'gow3-launcher');
            try {{
                $wc.DownloadFile($url1, $zip);
            }} catch {{
                Write-Host "Primary URL failed, trying secondary URL: $_";
                try {{
                    $wc.DownloadFile($url2, $zip);
                }} catch {{
                    Write-Error "İndirme Hatası: $_";
                    exit 2;
                }}
            }}
            Write-Host 'Extracting Windows package...';
            try {{
                Expand-Archive -Path $zip -DestinationPath $tempDir -Force;
            }} catch {{
                Write-Error "Arşiv Açma Hatası: $_";
                exit 3;
            }}

            $probe = Get-ChildItem -Path $tempDir -Recurse -Filter "spartanport-probe.exe" | Select-Object -First 1;
            if (!$probe) {{
                $probe = Get-ChildItem -Path $tempDir -Recurse -Filter "gow3-probe.exe" | Select-Object -First 1;
            }}
            if ($probe) {{
                $sourceBin = $probe.DirectoryName;
                $destBin = '{dest_bin}';
                if (!(Test-Path $destBin)) {{ New-Item -ItemType Directory -Path $destBin -Force | Out-Null }};
                Copy-Item "$sourceBin\*" -Destination $destBin -Recurse -Force;
                # Ensure gow3-probe.exe alias exists
                $targetProbe = Join-Path $destBin 'gow3-probe.exe';
                if (!(Test-Path $targetProbe) -and (Test-Path (Join-Path $destBin 'spartanport-probe.exe'))) {{
                    Copy-Item (Join-Path $destBin 'spartanport-probe.exe') -Destination $targetProbe -Force;
                }}
            }} else {{
                Write-Error "Oyun motoru binary dosyası extracted archive icinde bulunamadi!";
                exit 4;
            }}

            $base = '{base_dir}';
            $scripts = Get-ChildItem -Path $tempDir -Recurse -Directory -Filter "scripts" | Select-Object -First 1;
            if ($scripts -and !(Test-Path (Join-Path $base 'scripts'))) {{
                Copy-Item $scripts.FullName -Destination $base -Recurse -Force;
            }}
            $patches = Get-ChildItem -Path $tempDir -Recurse -Directory -Filter "patches" | Select-Object -First 1;
            if ($patches -and !(Test-Path (Join-Path $base 'patches'))) {{
                Copy-Item $patches.FullName -Destination $base -Recurse -Force;
            }}

            Remove-Item $tempDir -Recurse -Force;
            Remove-Item $zip -Force;
            Write-Host 'Windows engine download and extraction completed successfully.';
            "#,
            url1 = primary_url,
            url2 = secondary_url,
            dest_bin = dest_bin.to_string_lossy().replace('\'', "''"),
            base_dir = base_dir.to_string_lossy().replace('\'', "''")
        );

        let output = Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_code])
            .output()
            .map_err(|e| {
                let msg = format!("PowerShell Windows motoru indirme komutu çalıştırılamadı: {}", e);
                crate::log_error!("{}", msg);
                msg
            })?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        crate::log_info!("PowerShell engine download output: {}\nErrors: {}", stdout, stderr);

        if !output.status.success() {
            let msg = format!(
                "PowerShell üzerinden Windows motor paketi indirilemedi (Çıkış kodu: {:?})\nDetay:\n{}\n{}",
                output.status.code(),
                stdout.trim(),
                stderr.trim()
            );
            crate::log_error!("{}", msg);
            return Err(msg);
        }

        if find_game_engine(base_dir).is_some() {
            crate::log_info!("Windows game engine successfully installed at {}", dest_bin.display());
            return Ok("Windows oyun motoru başarıyla kuruldu!".to_string());
        }

        let msg = "Windows oyun motoru ('bin/spartanport-probe.exe' / 'bin/gow3-probe.exe') arşivden çıkarılamadı veya dosya bulunamadı.".to_string();
        crate::log_error!("{}", msg);
        Err(msg)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (base_dir, is_alternative, &dest_bin);
        Err("Bu fonksiyon yalnızca Windows üzerinde çalışır.".to_string())
    }
}

#[allow(dead_code)]
pub fn download_linux_engine(base_dir: &Path, is_alternative: bool) -> Result<String, String> {
    let dest_bin = base_dir.join("bin");
    let _ = fs::create_dir_all(&dest_bin);

    #[cfg(not(target_os = "windows"))]
    {
        crate::log_info!("Starting Linux game engine download (Alternative mode: {})...", is_alternative);
        let urls = if is_alternative {
            [
                "https://github.com/FelipePrado0/SpartanPort/releases/download/windows-v3.2.1/spartanport-x86_64.AppImage",
                "https://github.com/FelipePrado0/gow3_pc/releases/download/windows-v3.2.1/spartanport-x86_64.AppImage",
            ]
        } else {
            [
                "https://github.com/FelipePrado0/gow3_pc/releases/download/windows-v3.2.1/spartanport-x86_64.AppImage",
                "https://github.com/FelipePrado0/SpartanPort/releases/download/windows-v3.2.1/spartanport-x86_64.AppImage",
            ]
        };

        let temp_dir = std::env::temp_dir().join("gow3_linux_extracted");
        let _ = fs::remove_dir_all(&temp_dir);
        let _ = fs::create_dir_all(&temp_dir);
        let appimage_path = temp_dir.join("gow3-x86_64.AppImage");

        let mut download_success = false;
        let mut err_details = String::new();

        for url in urls {
            crate::log_info!("Attempting to download AppImage from: {}", url);
            let mut curl_args = vec!["-L", "--fail", "--connect-timeout", "20"];
            if is_alternative {
                curl_args.push("-k");
            }
            curl_args.extend(["-o", appimage_path.to_str().unwrap_or("")]);
            curl_args.insert(curl_args.len() - 2, url);

            let curl_res = Command::new("curl").args(&curl_args).output();
            match curl_res {
                Ok(output) if output.status.success() && appimage_path.is_file() => {
                    download_success = true;
                    crate::log_info!("Downloaded AppImage successfully via curl.");
                    break;
                }
                Ok(output) => {
                    let err = String::from_utf8_lossy(&output.stderr).to_string();
                    crate::log_warn!("curl failed: {}. Trying wget...", err);
                    let mut wget_args = vec!["--timeout=20"];
                    if is_alternative {
                        wget_args.push("--no-check-certificate");
                    }
                    wget_args.extend([url, "-O", appimage_path.to_str().unwrap_or("")]);
                    if let Ok(w_out) = Command::new("wget").args(&wget_args).output() {
                        if w_out.status.success() && appimage_path.is_file() {
                            download_success = true;
                            crate::log_info!("Downloaded AppImage successfully via wget.");
                            break;
                        } else {
                            err_details = format!("curl hatası: {}\nwget hatası: {}", err, String::from_utf8_lossy(&w_out.stderr));
                        }
                    } else {
                        err_details = format!("curl hatası: {}", err);
                    }
                }
                Err(e) => {
                    crate::log_warn!("curl execution failed: {}. Trying wget...", e);
                    let mut wget_args = vec!["--timeout=20"];
                    if is_alternative {
                        wget_args.push("--no-check-certificate");
                    }
                    wget_args.extend([url, "-O", appimage_path.to_str().unwrap_or("")]);
                    if let Ok(w_out) = Command::new("wget").args(&wget_args).output() {
                        if w_out.status.success() && appimage_path.is_file() {
                            download_success = true;
                            crate::log_info!("Downloaded AppImage successfully via wget.");
                            break;
                        } else {
                            err_details = format!("wget hatası: {}", String::from_utf8_lossy(&w_out.stderr));
                        }
                    } else {
                        err_details = format!("curl ve wget çalıştırılamadı: {}", e);
                    }
                }
            }
        }

        if !download_success {
            let _ = fs::remove_dir_all(&temp_dir);
            let msg = format!("Linux AppImage paketi indirilemedi.\nDetaylar:\n{}", err_details);
            crate::log_error!("{}", msg);
            return Err(msg);
        }

        let _ = Command::new("chmod")
            .args(["+x", &appimage_path.to_string_lossy()])
            .status();

        crate::log_info!("Extracting AppImage using --appimage-extract...");
        let ext_output = Command::new(&appimage_path)
            .arg("--appimage-extract")
            .current_dir(&temp_dir)
            .output();

        let mut extract_err = String::new();
        let mut extract_success = false;

        match ext_output {
            Ok(output) if output.status.success() => {
                let squash_root = temp_dir.join("squashfs-root");

                // Locate directory containing spartanport-probe or gow3-probe
                let candidates = [
                    squash_root.join("usr/share/spartanport/bin"),
                    squash_root.join("usr/share/gow3/bin"),
                    squash_root.join("bin"),
                    squash_root.join("usr/bin"),
                ];

                let probe_dir = candidates
                    .into_iter()
                    .find(|dir| dir.join("spartanport-probe").is_file() || dir.join("gow3-probe").is_file())
                    .or_else(|| {
                        find_file_recursive(&squash_root, "spartanport-probe")
                            .or_else(|| find_file_recursive(&squash_root, "gow3-probe"))
                            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                    });

                if let Some(source_bin) = probe_dir {
                    crate::log_info!("Found probe directory at: {}", source_bin.display());

                    // 1. Copy probe binary and all sibling assets into dest_bin
                    let _ = Command::new("cp")
                        .args(["-r", &format!("{}/.", source_bin.to_string_lossy()), &dest_bin.to_string_lossy()])
                        .status();
                    if dest_bin.join("spartanport-probe").is_file() {
                        let _ = Command::new("chmod")
                            .args(["+x", &dest_bin.join("spartanport-probe").to_string_lossy()])
                            .status();
                        let _ = Command::new("cp")
                            .args(["-f", &dest_bin.join("spartanport-probe").to_string_lossy(), &dest_bin.join("gow3-probe").to_string_lossy()])
                            .status();
                    }
                    if dest_bin.join("gow3-probe").is_file() {
                        let _ = Command::new("chmod")
                            .args(["+x", &dest_bin.join("gow3-probe").to_string_lossy()])
                            .status();
                    }
                    if dest_bin.join("spartanport-gpu-capabilities").is_file() {
                        let _ = Command::new("chmod")
                            .args(["+x", &dest_bin.join("spartanport-gpu-capabilities").to_string_lossy()])
                            .status();
                        let _ = Command::new("cp")
                            .args(["-f", &dest_bin.join("spartanport-gpu-capabilities").to_string_lossy(), &dest_bin.join("gow3-gpu-capabilities").to_string_lossy()])
                            .status();
                    }

                    // 2. Copy shared libraries from usr/lib and lib into dest_bin/lib
                    let dest_lib = dest_bin.join("lib");
                    let _ = fs::create_dir_all(&dest_lib);

                    for lib_candidate in [squash_root.join("usr/lib"), squash_root.join("lib")] {
                        if lib_candidate.is_dir() {
                            crate::log_info!("Copying shared libraries from {} to {}", lib_candidate.display(), dest_lib.display());
                            let _ = Command::new("cp")
                                .args(["-r", &format!("{}/.", lib_candidate.to_string_lossy()), &dest_lib.to_string_lossy()])
                                .status();
                        }
                    }

                    // 3. Copy shaders and fsr4_shaders if available
                    let shaders_src = squash_root.join("usr/share/spartanport/bin/shaders");
                    if shaders_src.is_dir() {
                        let dest_shaders = dest_bin.join("shaders");
                        let _ = fs::create_dir_all(&dest_shaders);
                        let _ = Command::new("cp")
                            .args(["-r", &format!("{}/.", shaders_src.to_string_lossy()), &dest_shaders.to_string_lossy()])
                            .status();
                    }
                    let fsr_src = squash_root.join("usr/share/spartanport/fsr4_shaders");
                    if fsr_src.is_dir() {
                        let dest_fsr = base_dir.join("fsr4_shaders");
                        let _ = fs::create_dir_all(&dest_fsr);
                        let _ = Command::new("cp")
                            .args(["-r", &format!("{}/.", fsr_src.to_string_lossy()), &dest_fsr.to_string_lossy()])
                            .status();
                    }

                    // 4. Copy scripts and patches if available in squashfs-root
                    let scripts_src = squash_root.join("scripts");
                    if scripts_src.is_dir() && !base_dir.join("scripts").is_dir() {
                        let _ = Command::new("cp")
                            .args(["-r", &format!("{}/.", scripts_src.to_string_lossy()), &base_dir.join("scripts").to_string_lossy()])
                            .status();
                    }
                    let patches_src = squash_root.join("patches");
                    if patches_src.is_dir() && !base_dir.join("patches").is_dir() {
                        let _ = Command::new("cp")
                            .args(["-r", &format!("{}/.", patches_src.to_string_lossy()), &base_dir.join("patches").to_string_lossy()])
                            .status();
                    }

                    extract_success = true;
                } else {
                    extract_err = "AppImage çıkarıldı ancak paket içinde oyun motoru binary dosyası bulunamadı.".to_string();
                    crate::log_error!("{}", extract_err);
                }
            }
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                extract_err = format!("AppImage çıkarma hatası (çıkış kodu {:?}): {}", output.status.code(), stderr);
            }
            Err(e) => {
                extract_err = format!("AppImage çıkarma komutu çalıştırılamadı: {}", e);
            }
        }

        let _ = fs::remove_dir_all(&temp_dir);

        if extract_success && find_game_engine(base_dir).is_some() {
            crate::log_info!("Linux game engine successfully installed at {}", dest_bin.display());
            return Ok("Linux oyun motoru başarıyla kuruldu!".to_string());
        }

        let msg = format!("Linux oyun motoru paketten çıkarılamadı.\nDetay:\n{}", extract_err);
        crate::log_error!("{}", msg);
        Err(msg)
    }

    #[cfg(target_os = "windows")]
    {
        let _ = (base_dir, is_alternative, &dest_bin);
        Err("Bu fonksiyon yalnızca Linux üzerinde çalışır.".to_string())
    }
}

pub fn download_engine(base_dir: &Path, is_alternative: bool) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        download_windows_engine(base_dir, is_alternative)
    }
    #[cfg(not(target_os = "windows"))]
    {
        download_linux_engine(base_dir, is_alternative)
    }
}

pub fn ensure_game_engine(base_dir: &Path) -> Result<PathBuf, String> {
    if let Some(p) = find_game_engine(base_dir) {
        return Ok(p);
    }

    // Try automatic download if missing
    let _ = download_engine(base_dir, false);
    if let Some(p) = find_game_engine(base_dir) {
        return Ok(p);
    }

    #[cfg(target_os = "windows")]
    {
        Err("Windows için oyun motoru ('bin/spartanport-probe.exe' / 'bin/gow3-probe.exe') bulunamadı! Lütfen arayüzdeki '📥 Motoru İndir' butonuna basarak indirin.".to_string())
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err("Linux için oyun motoru ('bin/spartanport-probe' / 'bin/gow3-probe') bulunamadı! Lütfen arayüzdeki '📥 Motoru İndir' butonuna basarak indirin.".to_string())
    }
}

/// Force terminates any running game processes (probe / wine / gamemoderun) on the system.
pub fn kill_game_processes(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        if pid > 0 {
            let _ = Command::new("taskkill")
                .args(["/F", "/T", "/PID", &pid.to_string()])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/IM", "spartanport-probe.exe"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/IM", "gow3-probe.exe"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/IM", "gow3.exe"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }

    #[cfg(not(target_os = "windows"))]
    {
        let my_pid = std::process::id();
        if pid > 0 && pid != my_pid {
            let _ = Command::new("kill")
                .args(["-9", &pid.to_string()])
                .output();
            let _ = Command::new("pkill")
                .args(["-9", "-P", &pid.to_string()])
                .output();
        }
        let _ = Command::new("pkill")
            .args(["-9", "-f", "spartanport-probe"])
            .output();
        let _ = Command::new("pkill")
            .args(["-9", "-x", "gow3-probe"])
            .output();
        let _ = Command::new("pkill")
            .args(["-9", "-f", "gow3-probe"])
            .output();
        let _ = Command::new("pkill")
            .args(["-9", "-f", "gow3-probe.exe"])
            .output();
        let _ = Command::new("pkill")
            .args(["-9", "-f", "spartanport-probe.exe"])
            .output();
    }
}

#[cfg(target_os = "windows")]
pub fn adjust_windows_windowed_mode(target_pid: u32) {
    std::thread::spawn(move || {
        use std::ffi::c_void;
        use std::time::{Duration, Instant};

        #[repr(C)]
        struct RECT {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }

        struct EnumContext {
            pid: u32,
            hwnd: *mut c_void,
        }

        unsafe extern "system" {
            fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdwProcessId: *mut u32) -> u32;
            fn GetWindowTextA(hwnd: *mut c_void, lp_string: *mut u8, n_max_count: i32) -> i32;
            fn EnumWindows(lpEnumFunc: unsafe extern "system" fn(*mut c_void, isize) -> i32, lParam: isize) -> i32;
            fn IsWindowVisible(hwnd: *mut c_void) -> i32;
            fn GetWindowLongPtrA(hWnd: *mut c_void, nIndex: i32) -> isize;
            fn SetWindowLongPtrA(hWnd: *mut c_void, nIndex: i32, dwNewLong: isize) -> isize;
            fn SetWindowPos(hWnd: *mut c_void, hWndInsertAfter: *mut c_void, X: i32, Y: i32, cx: i32, cy: i32, uFlags: u32) -> i32;
            fn ShowWindow(hWnd: *mut c_void, nCmdShow: i32) -> i32;
            fn SystemParametersInfoA(uiAction: u32, uiParam: u32, pvParam: *mut c_void, fWinIni: u32) -> i32;
            fn GetSystemMetrics(nIndex: i32) -> i32;
        }

        unsafe extern "system" fn enum_proc(hwnd: *mut c_void, lparam: isize) -> i32 {
            unsafe {
                let ctx = &mut *(lparam as *mut EnumContext);
                let mut proc_id = 0u32;
                GetWindowThreadProcessId(hwnd, &mut proc_id);
                if proc_id != std::process::id() && proc_id == ctx.pid && IsWindowVisible(hwnd) != 0 {
                    let mut title_buf = [0u8; 128];
                    let len = GetWindowTextA(hwnd, title_buf.as_mut_ptr(), 127);
                    if len > 0 {
                        let title = String::from_utf8_lossy(&title_buf[..len as usize]);
                        if title.contains("Launcher") || title.contains("gow3-launcher") {
                            return 1;
                        }
                    }
                    ctx.hwnd = hwnd;
                    return 0;
                }
            }
            1
        }

        let start = Instant::now();
        let mut target_hwnd: *mut c_void = std::ptr::null_mut();

        while start.elapsed() < Duration::from_secs(15) {
            let mut ctx = EnumContext {
                pid: target_pid,
                hwnd: std::ptr::null_mut(),
            };
            unsafe {
                EnumWindows(enum_proc, &mut ctx as *mut _ as isize);
            }
            if !ctx.hwnd.is_null() {
                target_hwnd = ctx.hwnd;
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }

        if target_hwnd.is_null() {
            return;
        }

        std::thread::sleep(Duration::from_millis(600));

        unsafe {
            let mut work_area: RECT = std::mem::zeroed();
            const SPI_GETWORKAREA: u32 = 0x0030;
            let ok = SystemParametersInfoA(SPI_GETWORKAREA, 0, &mut work_area as *mut _ as *mut c_void, 0);

            let screen_w = if ok != 0 { work_area.right - work_area.left } else { GetSystemMetrics(0) };
            let screen_h = if ok != 0 { work_area.bottom - work_area.top } else { GetSystemMetrics(1) };

            let (win_w, win_h) = if screen_w >= 2560 && screen_h >= 1440 {
                (1920, 1080)
            } else if screen_w > 1680 && screen_h > 940 {
                (1600, 900)
            } else if screen_w > 1360 && screen_h > 760 {
                (1280, 720)
            } else {
                ((screen_w * 85 / 100).max(800), (screen_h * 85 / 100).max(600))
            };

            let pos_x = work_area.left + ((screen_w - win_w) / 2).max(10);
            let pos_y = work_area.top + ((screen_h - win_h) / 2).max(10);

            const GWL_STYLE: i32 = -16;
            const WS_OVERLAPPEDWINDOW: isize = 0x00CF0000;
            const WS_VISIBLE: isize = 0x10000000;
            let current_style = GetWindowLongPtrA(target_hwnd, GWL_STYLE);
            SetWindowLongPtrA(target_hwnd, GWL_STYLE, current_style | WS_OVERLAPPEDWINDOW | WS_VISIBLE);

            const SWP_FRAMECHANGED: u32 = 0x0020;
            const SWP_SHOWWINDOW: u32 = 0x0040;
            const SWP_NOZORDER: u32 = 0x0004;
            const SW_RESTORE: i32 = 9;

            ShowWindow(target_hwnd, SW_RESTORE);
            SetWindowPos(
                target_hwnd,
                std::ptr::null_mut(),
                pos_x,
                pos_y,
                win_w,
                win_h,
                SWP_NOZORDER | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            );
        }
    });
}

/// Executes the full God of War III preparation and probe execution natively from Rust.
pub fn launch_gow3(
    base_dir: &Path,
    config: &LauncherConfig,
    use_gamemode: bool,
    running_pid: Option<Arc<AtomicU32>>,
) -> Result<i32, String> {
    crate::log_info!("Initiating God of War III launch sequence...");
    // Synchronize configuration files (gow3.ini, user/config.toml, etc.) before launch
    let _ = crate::tuner::apply_settings(base_dir, config);

    let game_dir = Path::new(&config.game_dir);
    if !game_dir.join("eboot.bin").is_file() {
        let msg = format!("Oyun klasöründe ('{}') 'eboot.bin' bulunamadı!", game_dir.display());
        crate::log_error!("{}", msg);
        return Err(msg);
    }

    crate::log_info!("Game directory verified: {}", game_dir.display());
    let probe_bin = ensure_game_engine(base_dir)?;
    crate::log_info!("Game engine binary found: {}", probe_bin.display());

    let out_dir = base_dir.join("out");
    fs::create_dir_all(&out_dir).map_err(|e| {
        let msg = format!("'out' klasörü oluşturulamadı: {}", e);
        crate::log_error!("{}", msg);
        msg
    })?;

    // Ensure assets exist (uses .runtime if scripts/ or patches/ are missing from disk)
    let (runtime_scripts, runtime_patches) = ensure_runtime_assets(base_dir)?;
    let scripts_path = if base_dir.join("scripts").is_dir() {
        base_dir.join("scripts")
    } else {
        runtime_scripts
    };
    let patches_path = if base_dir.join("patches").is_dir() {
        base_dir.join("patches")
    } else {
        runtime_patches
    };

    let log_path = base_dir.join("gow3_log.txt");
    let log_file = File::create(&log_path).map_err(|e| format!("Log dosyası oluşturulamadı: {}", e))?;
    let log_file_err = log_file
        .try_clone()
        .map_err(|e| format!("Log dosyası çoğaltılamadı: {}", e))?;

    let python = ensure_python(base_dir)?;

    // 1. Run mods.py
    let mods_dir = if base_dir.join("mods").is_dir() {
        base_dir.join("mods")
    } else if base_dir.join("gow3-linux/mods").is_dir() {
        base_dir.join("gow3-linux/mods")
    } else {
        base_dir.join("mods")
    };
    if !mods_dir.exists() {
        let _ = std::fs::create_dir_all(&mods_dir);
    }

    config.save_mods_config(base_dir);
    let mods_config_path = base_dir.join("mods_config.json");

    let mut mods_cmd = Command::new(&python);
    mods_cmd
        .arg(scripts_path.join("mods.py"))
        .arg(game_dir)
        .arg("--out")
        .arg(&out_dir)
        .arg("--mods-dir")
        .arg(&mods_dir)
        .arg("--enabled")
        .arg("1");

    if mods_config_path.exists() {
        mods_cmd.arg("--config").arg(&mods_config_path);
    }

    let mut effective_app0 = game_dir.to_path_buf();
    let mut mods_applied = false;

    if let Ok(output) = mods_cmd
        .env("PYTHONPATH", &scripts_path)
        .current_dir(base_dir)
        .output()
    {
        if let Ok(mut lf) = log_file.try_clone() {
            use std::io::Write;
            let _ = lf.write_all(&output.stdout);
            let _ = lf.write_all(&output.stderr);
        }
        if output.status.success() {
            let out_str = String::from_utf8_lossy(&output.stdout);
            if let Some(last_line) = out_str.lines().filter(|l| !l.trim().is_empty()).last() {
                let candidate = PathBuf::from(last_line.trim());
                if candidate.is_dir() {
                    crate::log_info!("Mods active. Mounting overlay directory: {:?}", candidate);
                    effective_app0 = candidate;
                    mods_applied = true;
                }
            }
        }
    }

    if !mods_applied && mods_dir.is_dir() {
        if let Some(rust_overlay) = build_rust_mod_overlay(game_dir, &out_dir, &mods_dir, config) {
            crate::log_info!("Rust mod overlay active (fallback). Mounting overlay: {:?}", rust_overlay);
            effective_app0 = rust_overlay;
            mods_applied = true;
        }
    }

    // 2. Run prepare.py (ELF parsing and analysis)
    let status = Command::new(&python)
        .arg(scripts_path.join("prepare.py"))
        .arg(game_dir)
        .arg("--out")
        .arg(&out_dir)
        .env("PYTHONPATH", &scripts_path)
        .current_dir(base_dir)
        .stdout(Stdio::from(log_file.try_clone().unwrap()))
        .stderr(Stdio::from(log_file_err.try_clone().unwrap()))
        .status()
        .map_err(|e| format!("prepare.py çalıştırılamadı: {}", e))?;

    if !status.success() {
        return Err("Oyun ikili dosyaları hazırlanamadı (prepare.py başarısız oldu).".to_string());
    }

    // 3. Run link_libc.py
    let status = Command::new(&python)
        .arg(scripts_path.join("link_libc.py"))
        .arg(game_dir)
        .arg("--out")
        .arg(&out_dir)
        .env("PYTHONPATH", &scripts_path)
        .current_dir(base_dir)
        .stdout(Stdio::from(log_file.try_clone().unwrap()))
        .stderr(Stdio::from(log_file_err.try_clone().unwrap()))
        .status()
        .map_err(|e| format!("link_libc.py çalıştırılamadı: {}", e))?;

    if !status.success() {
        return Err("Sistem kitaplığı bağlanamadı (link_libc.py başarısız oldu).".to_string());
    }

    // 4. Run link_modules.py
    let status = Command::new(&python)
        .arg(scripts_path.join("link_modules.py"))
        .arg(game_dir)
        .arg("--out")
        .arg(&out_dir)
        .env("PYTHONPATH", &scripts_path)
        .current_dir(base_dir)
        .stdout(Stdio::from(log_file.try_clone().unwrap()))
        .stderr(Stdio::from(log_file_err.try_clone().unwrap()))
        .status()
        .map_err(|e| format!("link_modules.py çalıştırılamadı: {}", e))?;

    if !status.success() {
        return Err("Oyun modülleri bağlanamadı (link_modules.py başarısız oldu).".to_string());
    }

    // 5. Run content_profile.py
    let _ = Command::new(&python)
        .arg(scripts_path.join("content_profile.py"))
        .arg(game_dir)
        .arg("--out")
        .arg(&out_dir)
        .arg("--sku")
        .arg("full")
        .env("PYTHONPATH", &scripts_path)
        .current_dir(base_dir)
        .stdout(Stdio::from(log_file.try_clone().unwrap()))
        .stderr(Stdio::from(log_file_err.try_clone().unwrap()))
        .status();

    // 6. Run launch_env.py to update graphics state
    let config_ini = base_dir.join("gow3.ini");
    let state_json = out_dir.join("graphics_state.json");
    let mut launch_env_vars = Vec::new();

    if let Ok(out) = Command::new(&python)
        .arg(scripts_path.join("launch_env.py"))
        .arg("--game")
        .arg(game_dir)
        .arg("--config")
        .arg(&config_ini)
        .arg("--state")
        .arg(&state_json)
        .env("PYTHONPATH", &scripts_path)
        .current_dir(base_dir)
        .output()
    {
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
            if let Some(updates) = val.get("updates").and_then(|u| u.as_object()) {
                for (k, v) in updates {
                    if let Some(s) = v.as_str() {
                        launch_env_vars.push((k.clone(), s.to_string()));
                    }
                }
            }
        }
    }

    // 7. Run patches.py
    let mut patch_list = Vec::new();
    let res_patch = match config.render_resolution.as_str() {
        "480p" => Some("Resolution Patch - 480p"),
        "720p" => Some("Resolution Patch - 720p"),
        "800p" => Some("Resolution Patch - 800p"),
        "1440p" => Some("Resolution Patch - 1440p"),
        "1800p" => Some("Resolution Patch - 1800p"),
        "4K" => Some("Resolution Patch - 4K"),
        _ => None,
    };

    if let Some(p) = res_patch {
        patch_list.push(p.to_string());
    } else {
        // Native resolution uses Texture Corruption Fix (which sets Video Arena to 2.25 GiB)
        patch_list.push("Bug Fix - Texture Corruption Fix".to_string());
    }

    patch_list.push("Bug Fix - Startup Black Screen".to_string());
    patch_list.push("Bug Fix - Intro Crash Fix".to_string());
    patch_list.push("Bug Fix - Trophy Unlock Fix".to_string());

    if config.bonus_play_fix {
        patch_list.push("Bug Fix - Bonus Play QTE and Enemy Spawning Fix".to_string());
    }

    if config.skip_cinematics {
        patch_list.push("Skip Any Video With X Button".to_string());
    }
    if config.patch_delta_time {
        let fps_patch = match config.target_fps {
            30 => Some("Frame Rate Patch - 30 FPS"),
            40 => Some("Frame Rate Patch - 40 FPS"),
            60 => Some("Frame Rate Patch - 60 FPS"),
            90 => Some("Frame Rate Patch - 90 FPS"),
            120 => Some("Frame Rate Patch - 120 FPS"),
            144 => Some("Frame Rate Patch - 144 FPS"),
            165 => Some("Frame Rate Patch - 165 FPS"),
            240 => Some("Frame Rate Patch - 240 FPS"),
            _ => None,
        };
        if let Some(p) = fps_patch {
            patch_list.push(p.to_string());
        }
    }
    if config.disable_motion_blur {
        patch_list.push("Graphics - Disable Motion Blur".to_string());
    }
    if config.disable_dof {
        patch_list.push("Graphics - Disable Depth of Field".to_string());
    }
    let patches_str = patch_list.join(";");

    // Prepare active patches directory: copy custom XML patches (excluding built-in) + XML patches from enabled mods
    let active_patches_dir = out_dir.join("active_patches");
    let _ = fs::remove_dir_all(&active_patches_dir);
    let _ = fs::create_dir_all(&active_patches_dir);

    // Copy any custom XML patches from patches_path (excluding built-in God_of_War_III_Remastered.xml)
    if patches_path.is_dir() {
        if let Ok(entries) = fs::read_dir(&patches_path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && p.extension().map_or(false, |ext| ext.eq_ignore_ascii_case("xml")) {
                    if let Some(file_name) = p.file_name() {
                        if !file_name.eq_ignore_ascii_case("God_of_War_III_Remastered.xml") {
                            let _ = fs::copy(&p, active_patches_dir.join(file_name));
                        }
                    }
                }
            }
        }
    }

    // Collect and copy all XML patches from enabled mods
    if mods_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&mods_dir) {
            for entry in entries.flatten() {
                let mod_path = entry.path();
                if !mod_path.is_dir() {
                    continue;
                }
                let mod_name = entry.file_name().to_string_lossy().to_string();
                if mod_name.starts_with('.')
                    || mod_name.eq_ignore_ascii_case("gow3-windows")
                    || mod_name.eq_ignore_ascii_case("gow3-linux")
                    || mod_path.join("run.py").is_file()
                {
                    continue;
                }
                if config.disabled_mods.contains(&mod_name) {
                    continue;
                }

                let mut xml_files = Vec::new();
                collect_xml_files(&mod_path, &mut xml_files);
                for xml_file in xml_files {
                    let file_name = xml_file.file_name().unwrap_or_default().to_string_lossy();
                    let safe_mod: String = mod_name
                        .chars()
                        .map(|c| if c.is_alphanumeric() { c } else { '_' })
                        .collect();
                    let dest = active_patches_dir.join(format!("{}_{}", safe_mod, file_name));
                    if fs::copy(&xml_file, &dest).is_ok() {
                        crate::log_info!("Mod XML patch applied: {:?}", xml_file);
                    }
                }
            }
        }
    }

    let _ = Command::new(&python)
        .arg(scripts_path.join("patches.py"))
        .arg("--out")
        .arg(&out_dir)
        .arg("--extra")
        .arg(&patches_str)
        .arg("--game-dir")
        .arg(game_dir)
        .arg("--patches-dir")
        .arg(&active_patches_dir)
        .env("PYTHONPATH", &scripts_path)
        .env("GOW3_FORCE_PATCHES", "1")
        .env("GOW3_PATCHES_ONLY", "1")
        .current_dir(base_dir)
        .stdout(Stdio::from(log_file.try_clone().unwrap()))
        .stderr(Stdio::from(log_file_err.try_clone().unwrap()))
        .status();

    // 8. Execute probe binary
    let boot_linked = out_dir.join("boot-linked.bin");
    let content_bin = out_dir.join("content.bin");
    let patches_bin = out_dir.join("patches.bin");
    let user_dir = base_dir.join("user");

    let has_gamemode = use_gamemode && {
        #[cfg(not(target_os = "windows"))]
        {
            Command::new("which")
                .arg("gamemoderun")
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        }
        #[cfg(target_os = "windows")]
        {
            false
        }
    };

    let mut cmd = if has_gamemode {
        let mut c = Command::new("gamemoderun");
        c.arg(&probe_bin);
        c
    } else {
        Command::new(&probe_bin)
    };

    cmd.arg(&boot_linked)
        .arg("--content-profile")
        .arg(&content_bin)
        .arg("--patches")
        .arg(&patches_bin)
        .arg("--app0")
        .arg(&effective_app0)
        .arg("--user")
        .arg(&user_dir)
        .arg("--timeout")
        .arg("0")
        .current_dir(base_dir);

    // Set base launch environment variables
    for (k, v) in launch_env_vars {
        cmd.env(k, v);
    }

    // Vulkan Layer Crash Prevention:
    // If third-party broken layers (such as lsfg-vk when missing its shader DLL) are registered as
    // implicit Vulkan layers on the system, vkCreateSwapchainKHR will crash with ErrorInitializationFailed.
    // By default, prevent lsfg from hooking and crashing GOW3 unless explicitly overridden.
    if std::env::var("VK_LOADER_LAYERS_DISABLE").is_err() {
        cmd.env("VK_LOADER_LAYERS_DISABLE", "*lsfg*");
    }

    // Hybrid GPU (PRIME Offload) Automatic Handling on Linux:
    // When running on dual GPU laptops (Intel iGPU + NVIDIA or AMD 2GB VRAM), Linux defaults to the
    // integrated GPU (which on older laptops like Haswell lacks modern Vulkan features and fails).
    // Automatically route rendering to the discrete GPU if detected and not overridden.
    #[cfg(target_os = "linux")]
    {
        if crate::system::detect_has_discrete_nvidia() {
            if std::env::var("__NV_PRIME_RENDER_OFFLOAD").is_err() {
                cmd.env("__NV_PRIME_RENDER_OFFLOAD", "1");
            }
            if std::env::var("__GLX_VENDOR_LIBRARY_NAME").is_err() {
                cmd.env("__GLX_VENDOR_LIBRARY_NAME", "nvidia");
            }
            if std::env::var("__VK_LAYER_NV_optimus").is_err() {
                cmd.env("__VK_LAYER_NV_optimus", "NVIDIA_only");
            }
        } else if crate::system::detect_has_discrete_amd() {
            if std::env::var("DRI_PRIME").is_err() {
                cmd.env("DRI_PRIME", "1");
            }
        }

        // NVIDIA & Mesa Driver Shader Disk Cache & Threading Optimization:
        // Maximize disk cache size and enable multithreaded command submission to prevent driver shader purge stutter.
        if std::env::var("__GL_SHADER_DISK_CACHE").is_err() {
            cmd.env("__GL_SHADER_DISK_CACHE", "1");
        }
        if std::env::var("__GL_SHADER_DISK_CACHE_SIZE").is_err() {
            cmd.env("__GL_SHADER_DISK_CACHE_SIZE", "10737418240");
        }
        if std::env::var("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP").is_err() {
            cmd.env("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP", "1");
        }
        if std::env::var("__GL_THREADED_OPTIMIZATIONS").is_err() {
            cmd.env("__GL_THREADED_OPTIMIZATIONS", "1");
        }
        if std::env::var("__GL_VRR_ALLOWED").is_err() {
            cmd.env("__GL_VRR_ALLOWED", "1");
        }
        if std::env::var("__GL_MaxFramesAllowed").is_err() {
            cmd.env("__GL_MaxFramesAllowed", "1");
        }
        if std::env::var("MESA_SHADER_CACHE_MAX_SIZE").is_err() {
            cmd.env("MESA_SHADER_CACHE_MAX_SIZE", "10G");
        }
    }

    // Apply launcher optimization overrides (dual GOW3_ and SPARTAN_ prefix for 100% engine compatibility)
    let mut dual_env: Vec<(String, String)> = Vec::new();
    let mut dual_remove: Vec<String> = Vec::new();
    let mut set_dual_env = |k: &str, v: &str| {
        dual_env.push((format!("GOW3_{}", k), v.to_string()));
        dual_env.push((format!("SPARTAN_{}", k), v.to_string()));
    };
    let mut remove_dual_env = |k: &str| {
        dual_remove.push(format!("GOW3_{}", k));
        dual_remove.push(format!("SPARTAN_{}", k));
    };

    set_dual_env("PREBUILT", "1");
    set_dual_env("FORCE_PATCHES", "1");
    set_dual_env("STREAM_MEMORY", "cached");
    set_dual_env("FULL_BARRIERS", "1");
    // Resolution & Upscaler configuration:
    // When native resolution is selected, GOW3_RENDER_RES and internal dimensions MUST NOT be set
    // in order to avoid an illegal 1:1 upscale pass and device loss ("TAA: remove GOW3_RENDER_RES to use native-resolution TAA").
    if let Some(res_env) = config.get_render_res_env_value() {
        let (internal_w, internal_h) = config.get_resolution_dimensions();
        set_dual_env("RENDER_RES", &res_env);
        set_dual_env("INTERNAL_WIDTH", &internal_w.to_string());
        set_dual_env("INTERNAL_HEIGHT", &internal_h.to_string());
    } else {
        remove_dual_env("RENDER_RES");
        remove_dual_env("INTERNAL_WIDTH");
        remove_dual_env("INTERNAL_HEIGHT");
    }

    // Upscaler configuration:
    // libgow3gpu explicitly tests `strcmp(getenv("GOW3_UPSCALER"), "none") == 0` to disable the upscaler.
    // Setting "off" or leaving it unset incorrectly enables the temporal upscaler.
    // Upscaler is only active when enabled AND resolution is scaled.
    if config.fsr_enabled && config.render_resolution != "native" {
        set_dual_env("UPSCALER", "fsr");
        set_dual_env("FSR1", "1");
        set_dual_env("RCAS", "1");
        set_dual_env("FSR_SHARPNESS", "0.8");
    } else {
        set_dual_env("UPSCALER", "none");
        set_dual_env("FSR1", "0");
        set_dual_env("RCAS", "0");
        set_dual_env("FSR_SHARPNESS", "0.0");
    }
    set_dual_env("OBJECT_MOTION", if config.disable_motion_blur { "0" } else { "1" });
    let rb_val = if config.patch_readbacks { "1" } else { "0" };
    set_dual_env("READBACKS", rb_val);
    set_dual_env("READBACK_LINEAR", rb_val);
    set_dual_env("FORCE_READBACK", rb_val);

    // Asynchronous & Stale Readbacks:
    // Decouples CPU from GPU fences. CPU reads use the previous frame's copy and CPU writes proceed
    // without stalling the render thread.
    let ar_val = if config.async_readbacks { "1" } else { "0" };
    set_dual_env("DEFERRED_READBACK", ar_val);
    set_dual_env("STALE_READBACK", ar_val);

    // CPU Thread Tuning:
    // Scale draw preparation workers and copy threads to CPU topology to prevent thread contention.
    let cpu_threads = if config.cached_hardware.cpu_threads > 0 {
        config.cached_hardware.cpu_threads
    } else {
        crate::system::detect_cpu_threads()
    };
    let (prep_workers, copy_threads) = if cpu_threads <= 4 {
        (2, 1)
    } else if cpu_threads <= 8 {
        (4, 2)
    } else if cpu_threads <= 12 {
        (6, 4)
    } else {
        (8, 4)
    };
    set_dual_env("PREP_WORKERS", &prep_workers.to_string());
    set_dual_env("COPY_THREADS", &copy_threads.to_string());

    set_dual_env("INTERP_INT_FIX", "1");
    set_dual_env("DIRECT_MEMORY_ACCESS", "1");
    set_dual_env("PIPELINE_CACHE", "1");
    set_dual_env("PIPELINE_BINARIES", "1");
    set_dual_env("PARALLEL_WARMUP", "1");
    if config.launch_while_compiling_shaders {
        // Fast launch: Start game immediately, warm up shaders in background
        set_dual_env("BACKGROUND_WARMUP", "1");
        set_dual_env("WAIT_WARMUP", "0");
    } else {
        // Pre-warm all Vulkan pipelines before gameplay starts to completely eliminate shader stutter
        set_dual_env("BACKGROUND_WARMUP", "0");
        set_dual_env("WAIT_WARMUP", "1");
    }

    // Clear experimental variables that cause shader corruption or texture explosions
    remove_dual_env("STAGING_KEEP_MB");
    remove_dual_env("COPY_MERGE_KB");
    remove_dual_env("HOT_PAGES");
    remove_dual_env("TEXTURE_HELPER");
    remove_dual_env("DRAW_PIPE");
    cmd.env_remove("__GL_YIELD");

    // Vulkan Recording Synchronization:
    // Asynchronous recording worker thread matches v1.8.2. Ensures smooth command buffer dispatch
    // without stalling the main thread, eliminating video intro flickers and save-load deadlocks.
    set_dual_env("VK_RECORD_THREAD", "1");

    // Presentation Thread: Dedicated Vulkan present thread ensures smooth swapchain pacing, eliminates video intro flashing,
    // and prevents save-load window freezing.
    set_dual_env("PRESENT_THREAD", "1");
    set_dual_env("ASYNC_FENCES", "1");
    set_dual_env("ASYNC_SHADERS", "1");

    let target_fps_str = if config.target_fps > 0 {
        config.target_fps.to_string()
    } else {
        "0".to_string()
    };
    set_dual_env("FPS_LIMIT", &target_fps_str);
    let eng_fps = if config.target_fps > 0 { &target_fps_str } else { "60" };
    set_dual_env("ENGINE_FPS", eng_fps);
    set_dual_env("DEFAULT_ENGINE_FPS", eng_fps);
    set_dual_env("VBLANK_HZ", eng_fps);
    set_dual_env("VSYNC", if config.vsync { "1" } else { "0" });

    let effective_budget = config.get_effective_vram_budget();
    set_dual_env("GC_BUDGET_MB", &effective_budget.to_string());
    set_dual_env("DMEM_POOL_MB", &config.dmem_mb.to_string());
    set_dual_env("DMEM_MB", &config.dmem_mb.to_string());
    set_dual_env("PATCHES", &patches_str);
    set_dual_env("PATCHES_ONLY", "1");
    set_dual_env("CONFIG", config_ini.to_string_lossy().as_ref());
    set_dual_env("GAME_DIR", game_dir.to_string_lossy().as_ref());
    if mods_applied {
        set_dual_env("MODS_DIR", effective_app0.to_string_lossy().as_ref());
    } else {
        remove_dual_env("MODS_DIR");
    }
    set_dual_env("MOD_TRACE", "1");

    // Native SDL3 window & taskbar icon for gow3-probe
    let icon_bmp = base_dir.join("gow3.bmp");
    let icon_png = base_dir.join("gow3.png");
    if icon_bmp.is_file() {
        set_dual_env("WINDOW_ICON", icon_bmp.to_string_lossy().as_ref());
    } else if icon_png.is_file() {
        set_dual_env("WINDOW_ICON", icon_png.to_string_lossy().as_ref());
    }
    set_dual_env(
        "FULLSCREEN",
        if config.display_mode != crate::config::DisplayMode::Windowed {
            "1"
        } else {
            "0"
        },
    );

    // Apply Controller and Keyboard mapping overrides
    let key_map = config.build_gow3_key_map();
    let pad_map = config.build_gow3_pad_map();
    set_dual_env("KEY_MAP", &key_map);
    set_dual_env("PAD_MAP", &pad_map);
    set_dual_env("HIDE_CURSOR", if config.hide_mouse_cursor { "1" } else { "0" });

    for (k, v) in dual_env {
        cmd.env(k, v);
    }
    for k in dual_remove {
        cmd.env_remove(k);
    }

    // Always preload custom input bridge on Linux (handles transparent mouse hiding & suppresses engine plain loading bar)
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(safe_lib) = ensure_safe_preload_lib(base_dir) {
            let mut preload = safe_lib.to_string_lossy().to_string();
            if let Ok(existing) = std::env::var("LD_PRELOAD") {
                if !existing.is_empty() {
                    preload = format!("{}:{}", preload, existing);
                }
            }
            cmd.env("LD_PRELOAD", preload);
        }
    }
    cmd.env(
        "SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS",
        if config.background_controller_input {
            "1"
        } else {
            "0"
        },
    );
    if config.deadzone_left > 0 {
        let dz = (config.deadzone_left as f32 / 100.0 * 32767.0) as u32;
        cmd.env("SDL_LINUX_JOYSTICK_DEADZONE", dz.to_string());
    }

    // Prepend bin directory to PATH so Windows/Linux loaders find bundled libraries
    let bin_dir = base_dir.join("bin");
    if bin_dir.is_dir() {
        if let Some(existing_path) = std::env::var_os("PATH") {
            let mut paths = vec![bin_dir.clone()];
            paths.extend(std::env::split_paths(&existing_path));
            if let Ok(new_path) = std::env::join_paths(paths) {
                cmd.env("PATH", new_path);
            }
        } else {
            cmd.env("PATH", &bin_dir);
        }
    }

    // Configure Linux dynamic library search paths for probe engine (bin/lib and bin/gpu)
    #[cfg(not(target_os = "windows"))]
    {
        let lib_dir = base_dir.join("bin/lib");
        let gpu_dir = base_dir.join("bin/gpu");
        let mut ld_paths = vec![lib_dir, gpu_dir, bin_dir.clone()];
        if let Some(existing_ld) = std::env::var_os("LD_LIBRARY_PATH") {
            ld_paths.extend(std::env::split_paths(&existing_ld));
        }
        if let Ok(new_ld) = std::env::join_paths(ld_paths) {
            cmd.env("LD_LIBRARY_PATH", new_ld);
        }
    }

    // Pipe stdout & stderr to gow3_log.txt
    cmd.stdout(Stdio::from(log_file));
    cmd.stderr(Stdio::from(log_file_err));

    crate::log_info!("Spawning game process (use_gamemode: {}, display_mode: {:?})...", use_gamemode, config.display_mode);
    let mut child = cmd.spawn().map_err(|e| {
        let msg = format!("Oyun başlatılamadı: {}", e);
        crate::log_error!("{}", msg);
        msg
    })?;
    let child_pid = child.id();
    crate::log_info!("Game process running with PID: {}", child_pid);

    if let Some(ref pid_holder) = running_pid {
        pid_holder.store(child_pid, Ordering::SeqCst);
    }

    // Windows Input Bridge: Install low-level mouse hook & 1ms timer resolution while the game is running
    #[cfg(target_os = "windows")]
    let _win_input_guard = crate::win_input::start_mouse_hook(child_pid, config.hide_mouse_cursor);

    #[cfg(target_os = "windows")]
    if config.display_mode == crate::config::DisplayMode::Windowed {
        adjust_windows_windowed_mode(child_pid);
    }

    let exit_status = child.wait().map_err(|e| {
        let msg = format!("Oyun beklenirken hata oluştu: {}", e);
        crate::log_error!("{}", msg);
        msg
    });

    if let Some(ref pid_holder) = running_pid {
        pid_holder.store(0, Ordering::SeqCst);
    }

    let status = exit_status?;
    let code = status.code().unwrap_or(-1);
    crate::log_info!("Game process exited with status code: {}", code);
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_python() {
        let py = find_python(Path::new("."));
        assert!(py.is_ok(), "Python 3 should be detected on the system");
    }

    #[test]
    fn test_ensure_runtime_assets() {
        let temp_dir = std::env::temp_dir().join("gow3_test_runtime");
        let _ = fs::remove_dir_all(&temp_dir);

        let res = ensure_runtime_assets(&temp_dir);
        assert!(res.is_ok());

        let (scripts_dir, patches_dir) = res.unwrap();
        assert!(scripts_dir.join("prepare.py").is_file());
        assert!(scripts_dir.join("link_libc.py").is_file());
        assert!(scripts_dir.join("link_modules.py").is_file());
        assert!(scripts_dir.join("patches.py").is_file());
        assert!(patches_dir.join("God_of_War_III_Remastered.xml").is_file());

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_collect_xml_files() {
        let temp_dir = std::env::temp_dir().join("gow3_test_collect_xml");
        let _ = fs::remove_dir_all(&temp_dir);
        let sub = temp_dir.join("subdir/nested");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("patch1.xml"), "<Patch/>").unwrap();
        fs::write(temp_dir.join("patch2.XML"), "<Patch/>").unwrap();
        fs::write(temp_dir.join("readme.txt"), "info").unwrap();

        let mut collected = Vec::new();
        collect_xml_files(&temp_dir, &mut collected);
        assert_eq!(collected.len(), 2);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_build_rust_mod_overlay() {
        let temp_dir = std::env::temp_dir().join("gow3_test_rust_mod_overlay");
        let _ = fs::remove_dir_all(&temp_dir);

        let game_dir = temp_dir.join("CUSA01715");
        let out_dir = temp_dir.join("out");
        let mods_dir = temp_dir.join("mods");

        fs::create_dir_all(game_dir.join("EXEC/WAD")).unwrap();
        fs::write(game_dir.join("EXEC/WAD/ORIG.WAD"), b"ORIG").unwrap();
        fs::write(game_dir.join("eboot.bin"), b"EBOOT").unwrap();

        let mod_a = mods_dir.join("ModA/dvdroot_ps4/EXEC/WAD");
        fs::create_dir_all(&mod_a).unwrap();
        fs::write(mod_a.join("ORIG.WAD"), b"MODDED").unwrap();

        let config = LauncherConfig::default();
        let overlay = build_rust_mod_overlay(&game_dir, &out_dir, &mods_dir, &config);
        assert!(overlay.is_some());
        let ov = overlay.unwrap();
        let modded_file = ov.join("EXEC/WAD/ORIG.WAD");
        assert!(modded_file.is_file());
        assert_eq!(fs::read(&modded_file).unwrap(), b"MODDED");

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
