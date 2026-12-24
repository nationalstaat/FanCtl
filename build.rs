#[path = "src/icon.rs"]
mod icon;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;

#[cfg(windows)]
const ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

/// Icone PNG 256x256 (Linux : icone de fenetre, lanceur .desktop, paquet Arch).
fn write_png(path: &Path) {
    let size = 256u32;
    let rgba = icon::rgba(size);
    let file = fs::File::create(path).expect("creation assets/icon.png");
    let mut encoder = png::Encoder::new(file, size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("en-tete PNG");
    writer.write_image_data(&rgba).expect("donnees PNG");
}

/// Encode une image RGBA en entree ICO au format DIB 32 bits (compatible windres/Inno).
#[cfg(windows)]
fn ico_dib(rgba: &[u8], size: u32) -> Vec<u8> {
    let s = size as usize;
    let mask_row = (s + 31) / 32 * 4;
    let xor_len = s * s * 4;
    let and_len = mask_row * s;
    let mut out = Vec::with_capacity(40 + xor_len + and_len);
    // BITMAPINFOHEADER : hauteur doublee (XOR + masque AND).
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&((xor_len + and_len) as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 16]); // resolution, couleurs, importantes
    // Pixels BGRA, de bas en haut.
    for y in (0..s).rev() {
        for x in 0..s {
            let i = (y * s + x) * 4;
            out.push(rgba[i + 2]);
            out.push(rgba[i + 1]);
            out.push(rgba[i]);
            out.push(rgba[i + 3]);
        }
    }
    // Masque AND : bit a 1 pour les pixels totalement transparents.
    for y in (0..s).rev() {
        let mut row = vec![0u8; mask_row];
        for x in 0..s {
            if rgba[(y * s + x) * 4 + 3] < 8 {
                row[x / 8] |= 0x80 >> (x % 8);
            }
        }
        out.extend_from_slice(&row);
    }
    out
}

/// Ecrit un fichier .ico multi-tailles a partir du generateur d'icone partage.
#[cfg(windows)]
fn write_ico(path: &Path) {
    let images: Vec<(u32, Vec<u8>)> = ICO_SIZES
        .iter()
        .map(|&s| (s, ico_dib(&icon::rgba(s), s)))
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, data) in &images {
        out.push(if *size >= 256 { 0 } else { *size as u8 });
        out.push(if *size >= 256 { 0 } else { *size as u8 });
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in &images {
        out.extend_from_slice(data);
    }
    fs::write(path, out).unwrap();
}

/// Compile la ressource Windows (icone + VERSIONINFO) et la lie dans fanctl.exe.
#[cfg(windows)]
fn emit_resource(out_dir: &Path, ico: &Path, cxx: &str) {
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let nums: Vec<String> = version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .take(4)
        .map(|s| s.to_string())
        .collect();
    let mut v4 = vec!["0".to_string(); 4];
    for (i, n) in nums.iter().enumerate() {
        v4[i] = n.clone();
    }
    let comma = v4.join(",");
    let ico_fwd = ico.to_string_lossy().replace('\\', "/");
    let rc_path = out_dir.join("fanctl.rc");
    let res_path = out_dir.join("fanctl.res");
    let rc = format!(
        r#"1 ICON "{ico_fwd}"
1 VERSIONINFO
FILEVERSION {comma}
PRODUCTVERSION {comma}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "FanCtl contributors\0"
      VALUE "FileDescription", "FanCtl - Controle des ventilateurs en temps reel\0"
      VALUE "FileVersion", "{version}\0"
      VALUE "InternalName", "fanctl\0"
      VALUE "LegalCopyright", "MIT License\0"
      VALUE "OriginalFilename", "fanctl.exe\0"
      VALUE "ProductName", "FanCtl\0"
      VALUE "ProductVersion", "{version}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    fs::write(&rc_path, rc).unwrap();

    // windres vit a cote de g++ (toolchain MSYS2/MinGW), sinon dans le PATH.
    let mut windres = Path::new(cxx).with_file_name(if cfg!(windows) { "windres.exe" } else { "windres" });
    if !windres.exists() {
        windres = PathBuf::from("windres");
    }
    let mut cmd = Command::new(&windres);
    prepend_cxx_path(&mut cmd, cxx);
    let output = match cmd.args(["-O", "coff", "-o"]).arg(&res_path).arg(&rc_path).output() {
        Ok(o) => o,
        Err(_) => {
            println!("cargo:warning=windres introuvable : icone et version non liees dans l'exe");
            return;
        }
    };
    if !output.status.success() {
        panic!(
            "windres a echoue (code {:?})\nstdout: {}\nstderr: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

#[cfg(windows)]
fn find_cxx() -> String {
    if let Ok(cxx) = env::var("CXX") {
        if !cxx.trim().is_empty() {
            return cxx;
        }
    }
    for candidate in [
        r"C:\msys64\mingw64\bin\g++.exe",
        r"C:\mingw64\bin\g++.exe",
        "g++",
    ] {
        if candidate == "g++" || Path::new(candidate).exists() {
            return candidate.to_string();
        }
    }
    "g++".to_string()
}

/// Place le dossier du compilateur en tete du PATH : les DLL runtime (libgcc, libwinpthread)
/// chargees par cc1plus/as/ld doivent etre celles de MSYS2, pas celles d'une autre toolchain.
#[cfg(windows)]
fn prepend_cxx_path(cmd: &mut Command, cxx: &str) {
    if let Some(dir) = Path::new(cxx).parent() {
        if !dir.as_os_str().is_empty() {
            let old = env::var("PATH").unwrap_or_default();
            cmd.env("PATH", format!("{};{}", dir.display(), old));
        }
    }
}

#[cfg(windows)]
fn emit_bins(out_dir: &Path, cpp_dir: &Path) {
    let mut header = String::from("// Genere par build.rs depuis cpp/pawnio/*.bin (modules PawnIO signes, LGPL-2.1).\n#pragma once\n#include <cstddef>\n");
    for (symbol, file) in [("LpcIo", "LpcIO.bin"), ("IntelMsr", "IntelMSR.bin")] {
        let path = cpp_dir.join("pawnio").join(file);
        println!("cargo:rerun-if-changed={}", path.display());
        let bytes = fs::read(&path).unwrap_or_else(|e| panic!("module PawnIO introuvable {}: {e}", path.display()));
        header.push_str(&format!(
            "alignas(16) static const unsigned char kPawn{symbol}Bin[] = {{"
        ));
        for (i, b) in bytes.iter().enumerate() {
            if i % 24 == 0 {
                header.push_str("\n    ");
            }
            header.push_str(&format!("0x{:02X},", b));
        }
        header.push_str(&format!(
            "\n}};\nstatic const size_t kPawn{symbol}BinSize = {};\n",
            bytes.len()
        ));
    }
    fs::write(out_dir.join("pawnio_bins.hpp"), header).unwrap();
}

/// Pont C++ Windows (fanbridge.dll) + icone ICO et ressource VERSIONINFO dans fanctl.exe.
#[cfg(windows)]
fn build_windows(manifest: &Path, cpp_dir: &Path, out_dir: &Path) {
    let obj_dir = out_dir.join("obj");
    fs::create_dir_all(&obj_dir).unwrap();
    emit_bins(out_dir, cpp_dir);

    let cxx = find_cxx();

    // Icone multi-tailles partagee (fenetre, exe, installateur) + ressource VERSIONINFO.
    let ico_path = manifest.join("assets").join("icon.ico");
    write_ico(&ico_path);
    emit_resource(out_dir, &ico_path, &cxx);

    let sources = [
        "io.cpp",
        "nvml.cpp",
        "superio.cpp",
        "hardware.cpp",
        "sim.cpp",
        "fanbridge.cpp",
    ];
    println!("cargo:rerun-if-changed=cpp");

    let mut objects = Vec::new();
    for src in sources {
        let input = cpp_dir.join(src);
        let obj = obj_dir.join(format!("{}.o", src.trim_end_matches(".cpp")));
        println!("cargo:rerun-if-changed={}", input.display());
        let mut compile = Command::new(&cxx);
        prepend_cxx_path(&mut compile, &cxx);
        let output = compile
            .args([
                "-std=c++20",
                "-O3",
                "-DNDEBUG",
                "-fno-exceptions",
                "-fno-rtti",
                "-fno-ident",
                "-Wall",
                "-Wextra",
                "-Wno-unused-parameter",
                "-Wno-cast-function-type",
                "-I",
            ])
            .arg(out_dir)
            .args(["-c"])
            .arg(&input)
            .arg("-o")
            .arg(&obj)
            .output()
            .unwrap_or_else(|e| panic!("impossible de lancer {cxx}: {e}"));
        if !output.status.success() {
            panic!(
                "compilation C++ echouee: {src} (code {:?}) cxx={cxx} obj={}\nstdout: {}\nstderr: {}\nTEMP={:?} TMP={:?} cwd={:?}",
                output.status.code(),
                obj.display(),
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
                env::var("TEMP"),
                env::var("TMP"),
                env::current_dir()
            );
        }
        objects.push(obj);
    }

    let dll = out_dir.join("fanbridge.dll");
    let implib = out_dir.join("libfanbridge.dll.a");
    let mut link = Command::new(&cxx);
    prepend_cxx_path(&mut link, &cxx);
    link.arg("-shared")
        .arg("-static")
        .arg("-static-libgcc")
        .arg("-static-libstdc++")
        .arg(format!("-Wl,--out-implib,{}", implib.display()))
        .arg("-Wl,--exclude-libs,ALL")
        .arg("-o")
        .arg(&dll);
    for obj in &objects {
        link.arg(obj);
    }
    link.arg("-ladvapi32");
    let status = link
        .status()
        .unwrap_or_else(|e| panic!("impossible de lancer {cxx} (edition de liens): {e}"));
    assert!(status.success(), "edition de liens de fanbridge.dll echouee");

    // Copie la DLL a cote de l'executable (target/<profil>/ et target/<profil>/deps/).
    if let Some(profile_dir) = out_dir.ancestors().find(|p| {
        matches!(p.file_name().and_then(|n| n.to_str()), Some("debug") | Some("release"))
    }) {
        let _ = fs::copy(&dll, profile_dir.join("fanbridge.dll"));
        let deps = profile_dir.join("deps");
        if deps.is_dir() {
            let _ = fs::copy(&dll, deps.join("fanbridge.dll"));
        }
    }

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=dylib=fanbridge");
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    // Icone PNG partagee (Linux et documentation) generee par le generateur pur Rust.
    println!("cargo:rerun-if-changed=src/icon.rs");
    write_png(&manifest.join("assets").join("icon.png"));

    // Le pont C++ / la ressource .ico ne concernent que la cible Windows.
    #[cfg(windows)]
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        build_windows(&manifest, &manifest.join("cpp"), &out_dir);
    }
    println!("cargo:rerun-if-env-changed=CXX");
    println!("cargo:rerun-if-changed=build.rs");
}
