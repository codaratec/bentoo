// SPDX-License-Identifier: MIT
//! Physical, finite Rust gate-tool discovery. Cargo plugins are never resolved
//! by Cargo/PATH: rustup must return the selected compiler's actual bin files.
//! The caller retains this value through execution and verifies it afterwards.
use super::*;
#[cfg(test)]
#[path = "gate_tools_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Tool {
    CargoFmt,
    Rustfmt,
    CargoClippy,
    ClippyDriver,
    Rustdoc,
}
impl Tool {
    fn name(self) -> &'static str {
        match self {
            Self::CargoFmt => "cargo-fmt",
            Self::Rustfmt => "rustfmt",
            Self::CargoClippy => "cargo-clippy",
            Self::ClippyDriver => "clippy-driver",
            Self::Rustdoc => "rustdoc",
        }
    }
    fn version_args(self) -> Vec<String> {
        // Preserve Cargo's external-plugin argv. In particular cargo-clippy's
        // execution branch skips argv[0] and the literal `clippy` argument.
        match self {
            Self::CargoFmt => vec!["fmt".into(), "--version".into()],
            Self::CargoClippy => vec!["clippy".into(), "--version".into()],
            _ => vec!["--version".into()],
        }
    }
}
#[derive(Clone, Debug, Serialize)]
struct Image {
    path: PathBuf,
    sha256: String,
    bytes: u64,
    identity: crate::native_file_ops::FileIdentity,
}
impl Image {
    fn capture(path: &Path) -> io::Result<(Self, Pinned)> {
        let path = path.canonicalize()?;
        crate::deck_assets::direct(&path)?;
        let (held, identity) = crate::native_file_ops::file_identity(&path)?;
        let bytes = read(&path, 256 << 20)?;
        if !(bytes.starts_with(b"MZ")
            || bytes.starts_with(b"\x7fELF")
            || bytes.starts_with(&[0xcf, 0xfa, 0xed, 0xfe])
            || bytes.starts_with(&[0xca, 0xfe, 0xba, 0xbe]))
        {
            return Err(invalid("Rust gate tool is not a native executable image"));
        }
        held.check()?;
        let image = Self {
            path: path.clone(),
            sha256: hash(&bytes),
            bytes: bytes.len() as u64,
            identity,
        };
        // Reuse the existing pinned-image policy. It holds a read-only image
        // with no write/delete sharing on Windows, without a new OS primitive.
        let pinned = Pinned::new(&Binary {
            path: path.clone(),
            sha256: image.sha256.clone(),
            bytes: image.bytes,
            name: "physical-rust-gate-tool".into(),
            kind: "tool".into(),
            source: path,
            test: false,
            links: crate::native_file_ops::file_link_count(&image.path)?,
        })?;
        image.verify()?;
        Ok((image, pinned))
    }
    fn verify(&self) -> io::Result<()> {
        crate::deck_assets::direct(&self.path)?;
        let (held, identity) = crate::native_file_ops::file_identity(&self.path)?;
        if identity != self.identity || self.path.canonicalize()? != self.path {
            return Err(invalid("Rust gate tool physical identity changed"));
        }
        let bytes = read(&self.path, 256 << 20)?;
        if bytes.len() as u64 != self.bytes || hash(bytes) != self.sha256 {
            return Err(invalid("Rust gate tool image changed after capture"));
        }
        held.check()
    }
}
#[derive(Clone, Debug, Serialize)]
pub(super) struct ToolReceipt {
    pub(super) path: PathBuf,
    pub(super) sha256: String,
    pub(super) bytes: u64,
    pub(super) version: String,
    identity: crate::native_file_ops::FileIdentity,
}
impl ToolReceipt {
    fn image(&self) -> Image {
        Image {
            path: self.path.clone(),
            sha256: self.sha256.clone(),
            bytes: self.bytes,
            identity: self.identity.clone(),
        }
    }
}
#[derive(Serialize)]
struct Proof {
    sysroot: PathBuf,
    bin: PathBuf,
    resolver: Image,
    tools: BTreeMap<Tool, ToolReceipt>,
}
pub(super) struct GateTools {
    compiler: Compiler,
    proof: Proof,
    bin: crate::native_file_ops::HeldDirectory,
    pins: Vec<Pinned>,
}
fn requested(values: &[Tool]) -> io::Result<BTreeSet<Tool>> {
    if values.is_empty() {
        return Err(invalid("at least one physical Rust gate tool is required"));
    }
    let mut result: BTreeSet<_> = values.iter().copied().collect();
    if result.contains(&Tool::CargoFmt) {
        result.insert(Tool::Rustfmt);
    }
    if result.contains(&Tool::CargoClippy) {
        result.insert(Tool::ClippyDriver);
    }
    Ok(result)
}
fn resolver() -> io::Result<PathBuf> {
    // Only the native rustup resolver is located on PATH, matching Compiler's
    // discovery boundary. No cargo-* command is searched on PATH.
    let names = std::env::var_os("PATH").ok_or_else(|| invalid("PATH is missing"))?;
    for parent in std::env::split_paths(&names) {
        let path = parent.join(if cfg!(windows) {
            "rustup.exe"
        } else {
            "rustup"
        });
        if path.is_file() {
            return path.canonicalize();
        }
    }
    Err(invalid("native rustup resolver was not found"))
}
fn physical(bin: &Path, path: &Path, tool: Tool) -> io::Result<PathBuf> {
    let path = path.canonicalize()?;
    let expected = if cfg!(windows) {
        format!("{}.exe", tool.name())
    } else {
        tool.name().into()
    };
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Rust gate tool has no parent"))?;
    if crate::deck_assets::directory_identity(parent)?.1
        != crate::deck_assets::directory_identity(bin)?.1
    {
        return Err(invalid(format!(
            "{} is not the selected compiler's physical sysroot/bin tool",
            tool.name()
        )));
    }
    let (_, actual) = crate::native_file_ops::file_identity(&path)?;
    let (_, expected) = crate::native_file_ops::file_identity(&bin.join(expected))?;
    if actual != expected {
        return Err(invalid(
            "Rust gate resolver returned a different physical tool file",
        ));
    }
    crate::deck_assets::direct(&path)?;
    Ok(path)
}
fn response(bytes: &[u8]) -> io::Result<String> {
    let raw = std::str::from_utf8(bytes).map_err(invalid)?;
    let line = raw
        .strip_suffix("\r\n")
        .or_else(|| raw.strip_suffix('\n'))
        .unwrap_or(raw);
    if line.is_empty()
        || line.len() > 4096
        || line.trim() != line
        || line.chars().any(char::is_control)
    {
        return Err(invalid("unexpected native Rust gate probe response"));
    }
    Ok(line.into())
}
fn version(tool: Tool, line: &str, compiler: &Compiler) -> io::Result<()> {
    let header=regex::Regex::new(r"^(rustfmt|clippy|rustdoc) ([0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?) \(([0-9a-f]{7,40}) ([0-9]{4}-[0-9]{2}-[0-9]{2})\)$").map_err(invalid)?;
    let matched = header
        .captures(line)
        .ok_or_else(|| invalid("unreviewed Rust gate tool version syntax"))?;
    let label = match tool {
        Tool::CargoFmt | Tool::Rustfmt => "rustfmt",
        Tool::CargoClippy | Tool::ClippyDriver => "clippy",
        Tool::Rustdoc => "rustdoc",
    };
    if &matched[1] != label {
        return Err(invalid("Rust gate version names a different tool"));
    }
    let field = |prefix: &str| {
        compiler
            .version
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .ok_or_else(|| invalid("compiler version lacks reviewed commit metadata"))
    };
    let commit = field("commit-hash: ")?;
    let date = field("commit-date: ")?;
    let release = field("release: ")?;
    if commit.len() != 40
        || !commit.bytes().all(|b| b.is_ascii_hexdigit())
        || !commit.starts_with(&matched[3])
        || date != &matched[4]
    {
        return Err(invalid(
            "Rust gate tool version is not bound to the selected compiler commit/date",
        ));
    }
    if tool == Tool::Rustdoc && release != &matched[2] {
        return Err(invalid(
            "rustdoc release differs from the selected rustc release",
        ));
    }
    Ok(())
}
fn probe(
    program: &Path,
    args: &[String],
    root: &Path,
    env: &BTreeMap<String, String>,
    log: &Path,
    cancel: &AtomicBool,
) -> io::Result<String> {
    let result = child(program, args, root, env, log, cancel)?;
    if !result.stderr.is_empty() {
        return Err(invalid(format!(
            "native Rust gate probe produced stderr: {}",
            log.display()
        )));
    }
    response(&result.stdout)
}
impl GateTools {
    pub(super) fn capture(
        root: &Path,
        compiler: &Compiler,
        stage: &Path,
        values: &[Tool],
        cancel: &AtomicBool,
    ) -> io::Result<Self> {
        compiler.verify()?;
        let requested = requested(values)?;
        let bin =
            crate::native_file_ops::hold_directory(&compiler.sysroot.join("bin").canonicalize()?)?;
        let root_bin = bin.path().to_path_buf();
        for path in [&compiler.cargo, &compiler.rustc] {
            let actual = path.canonicalize()?;
            let parent = actual
                .parent()
                .ok_or_else(|| invalid("compiler executable has no physical parent"))?;
            if crate::deck_assets::directory_identity(parent)?.1
                != crate::deck_assets::directory_identity(&root_bin)?.1
            {
                return Err(invalid(
                    "selected Cargo/rustc are not in the same physical sysroot/bin",
                ));
            }
        }
        let (resolver, resolver_pin) = Image::capture(&resolver()?)?;
        let mut pins = vec![resolver_pin];
        let mut images = BTreeMap::new();
        let mut environment = BTreeMap::from([
            (
                "CARGO".into(),
                host_path(&compiler.cargo).display().to_string(),
            ),
            (
                "RUSTC".into(),
                host_path(&compiler.rustc).display().to_string(),
            ),
            ("RUSTC_WRAPPER".into(), String::new()),
            ("RUSTC_WORKSPACE_WRAPPER".into(), String::new()),
        ]);
        for tool in requested {
            let output = probe(
                &resolver.path,
                &["which".into(), tool.name().into()],
                root,
                &environment,
                &stage.join(format!("{}-path.log", tool.name())),
                cancel,
            )?;
            let path = physical(&root_bin, &PathBuf::from(output), tool)?;
            let (image, pin) = Image::capture(&path)?;
            pins.push(pin);
            images.insert(tool, image);
        }
        for (tool, key) in [(Tool::Rustfmt, "RUSTFMT"), (Tool::Rustdoc, "RUSTDOC")] {
            if let Some(image) = images.get(&tool) {
                environment.insert(key.into(), host_path(&image.path).display().to_string());
            }
        }
        let mut tools = BTreeMap::new();
        for (tool, image) in images {
            let output = probe(
                &image.path,
                &tool.version_args(),
                root,
                &environment,
                &stage.join(format!("{}-version.log", tool.name())),
                cancel,
            )?;
            version(tool, &output, compiler)?;
            image.verify()?;
            tools.insert(
                tool,
                ToolReceipt {
                    path: image.path,
                    sha256: image.sha256,
                    bytes: image.bytes,
                    identity: image.identity,
                    version: output,
                },
            );
        }
        for (plugin, driver) in [
            (Tool::CargoFmt, Tool::Rustfmt),
            (Tool::CargoClippy, Tool::ClippyDriver),
        ] {
            if let Some(plugin) = tools.get(&plugin) {
                if tools
                    .get(&driver)
                    .is_none_or(|driver| plugin.version != driver.version)
                {
                    return Err(invalid("physical Cargo plugin and driver version differ"));
                }
            }
        }
        let out = Self {
            compiler: compiler.clone(),
            proof: Proof {
                sysroot: compiler.sysroot.clone(),
                bin: root_bin,
                resolver,
                tools,
            },
            bin,
            pins,
        };
        out.verify()?;
        Ok(out)
    }
    pub(super) fn path(&self, tool: Tool) -> io::Result<&Path> {
        Ok(&self.receipt(tool)?.path)
    }
    pub(super) fn receipt(&self, tool: Tool) -> io::Result<&ToolReceipt> {
        self.proof.tools.get(&tool).ok_or_else(|| {
            invalid(format!(
                "{} was not captured for this Rust gate",
                tool.name()
            ))
        })
    }
    pub(super) fn proof(&self) -> Value {
        json!(&self.proof)
    }
    pub(super) fn verify(&self) -> io::Result<()> {
        self.compiler.verify()?;
        self.bin.check()?;
        if self.proof.sysroot.canonicalize()? != self.compiler.sysroot.canonicalize()?
            || self.proof.bin != self.bin.path()
        {
            return Err(invalid("Rust gate toolchain directory changed"));
        }
        self.proof.resolver.verify()?;
        for (tool, receipt) in &self.proof.tools {
            physical(&self.proof.bin, &receipt.path, *tool)?;
            receipt.image().verify()?;
            version(*tool, &receipt.version, &self.compiler)?;
        }
        for pin in &self.pins {
            pin.check()?;
        }
        Ok(())
    }
}
