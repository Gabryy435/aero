use std::{env, fs, path::Path, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../Assets/aero.ico");
    println!("cargo:rerun-if-changed=../Assets/aero-setup.manifest");
    println!("cargo:rerun-if-env-changed=RC_EXE");
    let uscita = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let compiler = env::var_os("RC_EXE").map(PathBuf::from).unwrap_or_else(|| {
        let kits = PathBuf::from(env::var_os("ProgramFiles(x86)").expect("Windows SDK required"))
            .join("Windows Kits/10/bin");
        fs::read_dir(kits)
            .expect("Windows SDK required")
            .flatten()
            .map(|entry| entry.path().join("x64/rc.exe"))
            .filter(|file| file.is_file())
            .max()
            .expect("rc.exe not installed")
    });
    let mut voci = vec![("AeroHub", "Aero"), ("AeroAura", "Aero, Aura Sync")];
    if env::var_os("CARGO_FEATURE_SETUP").is_some() {
        voci.push(("Aero-Setup", "Aero Setup"));
        impacchetta(&uscita, "AERO_EXE", "aero");
        impacchetta(&uscita, "AURA_EXE", "aura");
    }
    for (programma, nome) in voci {
        let (rc, res) = (uscita.join(format!("{programma}.rc")), uscita.join(format!("{programma}.res")));
        fs::write(&rc, risorse(programma, nome)).unwrap();
        let status = Command::new(&compiler).args(["/nologo", "/fo"]).arg(&res).arg(&rc).status().expect("Cannot run Windows resource compiler");
        assert!(status.success(), "Aero icon and version resource compilation failed");
        println!("cargo:rustc-link-arg-bin={programma}={}", res.display());
        // Nel programma non resta il percorso di chi lo compila.
        println!("cargo:rustc-link-arg-bin={programma}=/PDBALTPATH:%_PDB%");
        if programma == "Aero-Setup" {
            println!("cargo:rustc-link-arg-bin={programma}=/MANIFEST:NO");
            // Le librerie si cercano solo in quelle di Windows: nella cartella dei download può esserci di tutto.
            println!("cargo:rustc-link-arg-bin={programma}=/DEPENDENTLOADFLAG:0x800");
        }
    }
}

/// Icona e versione. La versione sta scritta in un posto solo, Cargo.toml.
fn risorse(programma: &str, nome: &str) -> String {
    let v = |k: &str| env::var(format!("CARGO_PKG_VERSION_{k}")).unwrap();
    let (a, b, c, coda) = (v("MAJOR"), v("MINOR"), v("PATCH"), v("PRE"));
    let detta = format!("{a}.{b}{}", if c == "0" { String::new() } else { format!(".{c}") });
    let detta = match coda.strip_prefix("beta") {
        Some(giro) => format!("Beta {detta}{}", giro.strip_prefix('.').map_or(String::new(), |n| format!(" ({n})"))),
        None => detta,
    };
    let radice = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../Assets");
    let file = |n: &str| radice.join(n).display().to_string().replace('\\', "/");
    let manifesto = if programma == "Aero-Setup" { format!("1 24 \"{}\"\n", file("aero-setup.manifest")) } else { String::new() };
    format!(r#"#pragma code_page(65001)
1 ICON "{icona}"
{manifesto}1 VERSIONINFO
 FILEVERSION {a},{b},{c},0
 PRODUCTVERSION {a},{b},{c},0
 FILEOS 0x40004
 FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "FileDescription", "{nome}"
            VALUE "ProductName", "Aero"
            VALUE "InternalName", "{programma}"
            VALUE "OriginalFilename", "{programma}.exe"
            VALUE "FileVersion", "{a}.{b}.{c}.0"
            VALUE "ProductVersion", "{detta}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#, icona = file("aero.ico"))
}

/// Un programma già compilato, compresso e con la sua impronta, pronto da mettere dentro l'installatore.
fn impacchetta(uscita: &Path, quale: &str, nome: &str) {
    use sha2::Digest;
    use std::io::Write;
    println!("cargo:rerun-if-env-changed={quale}");
    let exe = env::var(quale).unwrap_or_else(|_| panic!("{quale}: il percorso del programma da installare (lo prepara build.ps1)"));
    println!("cargo:rerun-if-changed={exe}");
    let b = fs::read(exe).unwrap_or_else(|e| panic!("{quale}: {e}"));
    let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::best());
    z.write_all(&b).unwrap();
    fs::write(uscita.join(format!("{nome}.z")), z.finish().unwrap()).unwrap();
    let sha: String = sha2::Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect();
    fs::write(uscita.join(format!("{nome}.sha")), sha).unwrap();
}
