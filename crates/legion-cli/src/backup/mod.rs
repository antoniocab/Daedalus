//! D-015. A .daedalus package contains authenticated versioned JSON, never executable SQL.
pub(crate) mod repo;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, AeadCore, OsRng},
};
use clap::{Args, Subcommand};
use legion::{ProjectData, Store};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::{NamedTempFile, tempdir_in};
use uuid::Uuid;
use zeroize::Zeroizing;
const MAGIC: &[u8] = b"DAEDALUS\x01";
const MAX: usize = 128 * 1024 * 1024;
const CONFIG: &str = ".daedalus/legion.json";

#[derive(Subcommand)]
pub enum Cmd {
    /// Crea un archivo de clave secreto nuevo. Guárdalo aparte.
    Keygen { file: PathBuf },
    /// Lista los proyectos locales con su UUID
    List,
    /// Vincula a esta carpeta un proyecto cuya ruta anterior ya no existe
    Move { id: Uuid },
    /// Examina el alcance y las exclusiones sin escribir un paquete
    Preview(Scope),
    /// Guarda una instantánea cifrada en una carpeta existente
    Create {
        dest: PathBuf,
        #[arg(long)]
        key_file: PathBuf,
        #[command(flatten)]
        scope: Scope,
        /// Para planificadores externos. Omite cuando hay una copia reciente verificada
        #[arg(long)]
        scheduled: bool,
        #[arg(long,default_value_t=6,value_parser=clap::value_parser!(u32).range(1..))]
        every_hours: u32,
        #[arg(long,default_value_t=30,value_parser=clap::value_parser!(u32).range(1..))]
        keep_days: u32,
    },
    /// Comprueba la clave, autenticidad e inventario sin abrir la base local
    Inspect(Input),
    /// Importa un proyecto sin sobrescribir datos ni ejecutar sus tareas
    Restore {
        #[command(flatten)]
        input: Input,
        /// Obligatorio si el paquete incluye varios proyectos
        #[arg(long)]
        id: Option<Uuid>,
        /// Asigna una identidad nueva a una copia independiente
        #[arg(long)]
        fork: bool,
        /// Recupera también los archivos en una carpeta vacía
        #[arg(long)]
        code: bool,
        /// Recupera solo la configuración de Discovery en una carpeta vacía
        #[arg(long, conflicts_with = "code")]
        config: bool,
    },
}
#[derive(Args)]
pub struct Input {
    package: PathBuf,
    #[arg(long)]
    key_file: PathBuf,
}
#[derive(Args)]
pub struct Scope {
    /// Todas las identidades registradas en este equipo
    #[arg(long)]
    all: bool,
    /// Incluye ramas y etiquetas de Git, índice y cambios locales rastreados
    #[arg(long)]
    code: bool,
    /// Fichero nuevo no ignorado. Ruta relativa, repetir por fichero
    #[arg(long, requires = "code", conflicts_with = "all")]
    extra: Vec<String>,
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}
fn read_file(path: &Path, max: usize) -> Result<Vec<u8>> {
    let meta = path
        .symlink_metadata()
        .with_context(|| format!("No se puede leer {}", path.display()))?;
    ensure!(
        meta.is_file() && meta.len() <= max as u64,
        "Fichero inválido, enlace o tamaño excesivo"
    );
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= max, "Fichero demasiado grande");
    Ok(bytes)
}
pub(crate) fn check_path(path: &str) -> Result<()> {
    for part in path.split('/') {
        let s = part.to_lowercase();
        ensure!(
            !s.is_empty()
                && !s.contains(['\\', ':'])
                && !s.ends_with(['.', ' '])
                && !s.chars().any(char::is_control)
                && !matches!(
                    s.as_str(),
                    ".git"
                        | ".ssh"
                        | ".aws"
                        | ".npmrc"
                        | ".pypirc"
                        | "target"
                        | "node_modules"
                        | ".venv"
                        | "__pycache__"
                        | "id_rsa"
                        | "id_ed25519"
                        | "credentials.json"
                )
                && (!s.starts_with(".env") || s == ".env.example")
                && ![
                    ".key",
                    ".pem",
                    ".p12",
                    ".sqlite",
                    ".sqlite3",
                    ".db",
                    ".daedalus-key"
                ]
                .iter()
                .any(|e| s.ends_with(e)),
            "Ruta no portable o sensible · {part}"
        );
    }
    Ok(())
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Blob {
    hash: String,
    bytes: usize,
    data: String,
}
impl Blob {
    fn new(raw: &[u8]) -> Self {
        Self {
            hash: hash(raw),
            bytes: raw.len(),
            data: B64.encode(raw),
        }
    }
    fn decode(&self) -> Result<Vec<u8>> {
        let data = B64.decode(&self.data)?;
        ensure!(
            self.bytes == data.len() && self.hash == hash(&data),
            "Huella de archivo incorrecta"
        );
        Ok(data)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    project: ProjectData,
    revision: Option<String>,
    config: Option<Blob>,
    code: Option<repo::Code>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    version: u32,
    created: u64,
    scope: String,
    entries: Vec<Entry>,
}
impl Package {
    fn summary(&self) -> Result<()> {
        let list = self
            .entries
            .iter()
            .map(|e| {
                serde_json::json!({
                    "uuid":e.project.id,"name":e.project.name,"git_head":e.revision,
                    "threads":e.project.sessions.len(),"goals":e.project.goals.len(),"facts":e.project.facts.len(),
                    "discovery":e.config.is_some(),"code":e.code.as_ref().map(|c|c.inventory())
                })
            })
            .collect::<Vec<_>>();
        super::show(
            &serde_json::json!({"version":self.version,"created_unix":self.created,"projects":list}),
        )
    }
    fn capture(store: &Store, scope: &Scope) -> Result<Self> {
        let mut entries = vec![];
        for (root, project) in store.export(scope.all)? {
            ensure!(
                root.is_dir() && root.canonicalize()? == root,
                "Proyecto desconectado o movido · {}",
                project.id
            );
            let revision = repo::head(&root)?;
            let config = root.join(CONFIG);
            let config = if config.try_exists()? {
                ensure!(config.canonicalize()? == config, "Configuración enlazada");
                let bytes = read_file(&config, 1024 * 1024)?;
                serde_json::from_slice::<serde_json::Value>(&bytes)?;
                repo::scan(&["stdin"], &root, Some(&bytes))?;
                Some(Blob::new(&bytes))
            } else {
                None
            };
            repo::scan(&["stdin"], &root, Some(&serde_json::to_vec(&project)?))?;
            let code = if scope.code {
                Some(repo::capture(&root, &scope.extra, &revision)?)
            } else {
                None
            };
            entries.push(Entry {
                project,
                revision,
                config,
                code,
            });
        }
        Ok(Self {
            version: 1,
            created: now()?,
            scope: scope.tag(store),
            entries,
        })
    }
}
impl Scope {
    fn tag(&self, store: &Store) -> String {
        let id = if self.all { "all" } else { store.project_id() };
        format!(
            "{}-{}-{}",
            id,
            if self.code { "code" } else { "memory" },
            &hash(self.extra.join("\0").as_bytes())[..12]
        )
    }
}
fn cipher(file: &Path) -> Result<XChaCha20Poly1305> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(
            file.metadata()?.permissions().mode() & 0o077 == 0,
            "Restringe la clave a su propietario (chmod 600)"
        );
    }
    let raw = Zeroizing::new(read_file(file, 32)?);
    XChaCha20Poly1305::new_from_slice(&raw)
        .map_err(|_| anyhow::anyhow!("La clave requiere 32 bytes aleatorios"))
}
fn keygen(file: &Path) -> Result<()> {
    let key = Zeroizing::new(XChaCha20Poly1305::generate_key(&mut OsRng).to_vec());
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut out = opts.open(file)?;
    out.write_all(&key)?;
    out.sync_all()?;
    println!("Guarda la clave por separado. Sin ella no podrás recuperar la copia.");
    Ok(())
}
fn open(file: &Path, cipher: &XChaCha20Poly1305) -> Result<(Package, String)> {
    let data = read_file(file, MAX + 64)?;
    let raw = data
        .strip_prefix(MAGIC)
        .context("Formato o versión no compatible")?;
    ensure!(raw.len() >= 40, "Paquete truncado");
    let plain = Zeroizing::new(
        cipher
            .decrypt(XNonce::from_slice(&raw[..24]), &raw[24..])
            .map_err(|_| anyhow::anyhow!("Clave incorrecta o copia dañada"))?,
    );
    let package: Package = serde_json::from_slice(&plain)?;
    ensure!(
        package.version == 1 && !package.entries.is_empty(),
        "Versión o inventario inválido"
    );
    let mut ids = std::collections::HashSet::new();
    for e in &package.entries {
        ensure!(ids.insert(e.project.id), "UUID duplicado");
        if let Some(config) = &e.config {
            config.decode()?;
        }
        if let Some(code) = &e.code {
            code.validate()?;
        }
    }
    Ok((package, hash(&plain)))
}
fn save(package: &Package, dest: &Path, cipher: &XChaCha20Poly1305) -> Result<()> {
    let bytes = Zeroizing::new(serde_json::to_vec(package)?);
    ensure!(bytes.len() <= MAX, "El paquete supera 128 MiB");
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let sealed = cipher
        .encrypt(&nonce, bytes.as_slice())
        .map_err(|_| anyhow::anyhow!("Fallo de cifrado"))?;
    let mut temp = NamedTempFile::new_in(dest)?;
    temp.write_all(MAGIC)?;
    temp.write_all(&nonce)?;
    temp.write_all(&sealed)?;
    temp.as_file().sync_all()?;
    ensure!(
        open(temp.path(), cipher)?.1 == hash(&bytes),
        "La verificación de escritura falló"
    );
    let final_path = dest.join(format!(
        "legion-{}-{}-{}.daedalus",
        package.scope,
        package.created,
        Uuid::new_v4()
    ));
    temp.persist_noclobber(&final_path)?;
    #[cfg(unix)]
    fs::File::open(dest)?.sync_all()?;
    println!(
        "Copia local cifrada y verificada · {}",
        final_path.display()
    );
    eprintln!("No se ha confirmado una réplica externa. Conserva una copia en otro dispositivo.");
    Ok(())
}
fn previous(dest: &Path, tag: &str, cipher: &XChaCha20Poly1305) -> Result<Vec<(u64, PathBuf)>> {
    let mut list = vec![];
    for file in fs::read_dir(dest)? {
        let path = file?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with(&format!("legion-{tag}-"))
            && name.ends_with(".daedalus")
            && let Ok((old, _)) = open(&path, cipher)
            && old.scope == tag
        {
            list.push((old.created, path));
        }
    }
    Ok(list)
}
fn restore(
    db: &Path,
    root: &Path,
    input: Input,
    id: Option<Uuid>,
    fork: bool,
    code: bool,
    config: bool,
) -> Result<()> {
    let (package, digest) = open(&input.package, &cipher(&input.key_file)?)?;
    package.summary()?;
    ensure!(
        id.is_some() || package.entries.len() == 1,
        "Selecciona un proyecto con --id UUID"
    );
    let e = package
        .entries
        .iter()
        .find(|e| id.is_none_or(|id| e.project.id == id))
        .context("Proyecto ausente en la copia")?;
    let identity = format!("{digest}:{}:{fork}:{code}:{config}", e.project.id);
    let mut store = Store::open(db, root)?;
    if store.imported(&identity)? {
        println!("Copia ya importada · {}", store.project_id());
        return Ok(());
    }
    let stage = if code || config {
        ensure!(
            root.read_dir()?.next().is_none(),
            "Se requiere una carpeta de destino vacía"
        );
        let parent = root.parent().context("Destino no permitido")?;
        let tmp = tempdir_in(parent)?;
        if code {
            repo::unpack(
                e.code.as_ref().context("Esta copia no incluye código")?,
                &e.revision,
                tmp.path(),
            )?;
        }
        if let Some(data) = &e.config {
            let path = tmp.path().join(CONFIG);
            if !path.try_exists()? {
                let folder = tmp.path().join(".daedalus");
                fs::create_dir_all(&folder)?;
                ensure!(
                    folder.canonicalize()? == folder,
                    "Ruta de configuración no válida"
                );
                fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(path)?
                    .write_all(&data.decode()?)?;
            } else {
                ensure!(
                    read_file(&path, 1024 * 1024)? == data.decode()?,
                    "Configuración incompatible"
                );
            }
        } else if config {
            bail!("Sin configuración de Discovery en el paquete")
        }
        Some(tmp)
    } else {
        if repo::head(root)? != e.revision {
            eprintln!(
                "HEAD distinto. Las evidencias son históricas y los parches requieren validar su base."
            );
        }
        None
    };
    let mut installed = false;
    let result = store.import(&e.project, &identity, fork, || {
        if let Some(tmp) = &stage {
            ensure!(root.read_dir()?.next().is_none(), "Destino modificado");
            fs::rename(tmp.path(), root)?;
            installed = true;
        }
        Ok(())
    });
    if result.is_err()
        && installed
        && let Some(tmp) = stage
    {
        // Preserve the recovered files if the DB commit failed.
        let saved = tmp.keep();
        fs::rename(root, &saved)?;
        fs::create_dir(root)?;
        eprintln!("Archivos recuperados conservados en {}", saved.display());
    }
    result?;
    println!(
        "Proyecto restaurado · {}. Ninguna tarea iniciada.",
        store.project_id()
    );
    Ok(())
}

pub fn run(cmd: Cmd, db: &Path, project: &Path) -> Result<()> {
    match cmd {
        Cmd::Keygen { file } => keygen(&file),
        Cmd::Inspect(input) => open(&input.package, &cipher(&input.key_file)?)?.0.summary(),
        Cmd::Restore {
            input,
            id,
            fork,
            code,
            config,
        } => restore(db, &project.canonicalize()?, input, id, fork, code, config),
        action => {
            let mut store = match &action {
                Cmd::List
                | Cmd::Preview(Scope { all: true, .. })
                | Cmd::Create {
                    scope: Scope { all: true, .. },
                    ..
                } => Store::open_catalog(db)?,
                _ => Store::open(db, project)?,
            };
            match action {
                Cmd::List => super::show(&store.projects()?),
                Cmd::Move { id } => store.relocate(id),
                Cmd::Preview(scope) => {
                    let p = Package::capture(&store, &scope)?;
                    p.summary()?;
                    println!(
                        "Se excluyen credenciales, cachés y ficheros nuevos no seleccionados. Sin --code recupera el código por separado."
                    );
                    Ok(())
                }
                Cmd::Create {
                    dest,
                    key_file,
                    scope,
                    scheduled,
                    every_hours,
                    keep_days,
                } => {
                    ensure!(dest.is_dir(), "Destino desconectado o inexistente");
                    let dest = dest.canonicalize()?;
                    let key = key_file.canonicalize()?;
                    ensure!(!key.starts_with(&dest), "Guarda la clave fuera del destino");
                    if scope.code {
                        for (id, root) in store.projects()? {
                            if scope.all || id == store.project_id() {
                                ensure!(
                                    !key.starts_with(root),
                                    "Guarda la clave fuera del proyecto"
                                );
                            }
                        }
                    }
                    let cipher = cipher(&key)?;
                    let mut tag = format!("auto-{}", scope.tag(&store));
                    if scheduled && scope.all {
                        let mut ids = store
                            .projects()?
                            .into_iter()
                            .map(|(id, _)| id)
                            .collect::<Vec<_>>();
                        ids.sort();
                        tag.push_str(&format!("-{}", &hash(ids.join(",").as_bytes())[..16]));
                    }
                    let old = if scheduled {
                        previous(&dest, &tag, &cipher)?
                    } else {
                        vec![]
                    };
                    let time = now()?;
                    if old
                        .iter()
                        .any(|(t, _)| *t <= time && time - t < u64::from(every_hours) * 3600)
                    {
                        println!("Ya existe una copia reciente verificada.");
                        return Ok(());
                    }
                    let mut p = Package::capture(&store, &scope)?;
                    if scheduled {
                        p.scope = tag;
                    }
                    p.summary()?;
                    save(&p, &dest, &cipher)?;
                    rotate(old, time, keep_days)
                }
                _ => unreachable!(),
            }
        }
    }
}

fn rotate(old: Vec<(u64, PathBuf)>, time: u64, keep_days: u32) -> Result<()> {
    for (t, path) in old {
        if time.saturating_sub(t) > u64::from(keep_days) * 86400 {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retention_only_expires_older_verified_snapshots() -> Result<()> {
        let d = tempfile::tempdir()?;
        let old = d.path().join("old");
        let boundary = d.path().join("boundary");
        let manual = d.path().join("manual");
        for file in [&old, &boundary, &manual] {
            fs::write(file, b"test")?;
        }
        rotate(vec![(0, old.clone()), (1, boundary.clone())], 86401, 1)?;
        assert!(!old.exists() && boundary.exists() && manual.exists());
        Ok(())
    }
}
