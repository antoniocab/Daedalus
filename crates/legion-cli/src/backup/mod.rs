//! D-015. A .daedalus package contains authenticated versioned JSON, never executable SQL.
pub(crate) mod repo;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{AeadCore, AeadInPlace, OsRng},
};
use clap::{Args, Subcommand};
use legion::{ProjectData, ProjectDecision, Store};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::NamedTempFile;
use uuid::Uuid;
use zeroize::Zeroizing;
const LEGACY: &[u8] = b"DAEDALUS\x01";
const MAGIC: &[u8] = b"DAEDALUS\x02";
const MAX: usize = 128 * 1024 * 1024;
const CONFIG: &str = ".daedalus/legion.json";

#[derive(Subcommand)]
pub enum Cmd {
    /// Crea un archivo de clave secreto nuevo. Guárdalo aparte.
    Keygen { file: PathBuf },
    /// Lista los proyectos locales con su UUID
    List,
    /// Muestra el estado de cada vínculo local, incluidos los proyectos separados
    Links,
    /// Confirma que la carpeta actual corresponde al UUID histórico de esta ruta
    Bind { id: Uuid },
    /// Crea un proyecto independiente en esta ruta y conserva el historial anterior separado
    Separate { id: Uuid },
    /// Localiza el proyecto anterior en otra carpeta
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
    let file = legion::local::regular(path)?;
    let meta = file
        .metadata()
        .with_context(|| format!("No se puede leer {}", path.display()))?;
    ensure!(
        meta.is_file() && meta.len() <= max as u64,
        "Fichero inválido, enlace o tamaño excesivo"
    );
    let mut bytes = Vec::new();
    file.take(max as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= max, "Fichero demasiado grande");
    Ok(bytes)
}
pub(crate) use legion::local::check_path;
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
    fn capture(db: &Path, store: &Store, scope: &Scope) -> Result<Self> {
        let mut entries = vec![];
        for (root, project) in store.export(scope.all)? {
            ensure!(
                store.project_root(project.id)? == root,
                "Proyecto desconectado o movido · {}",
                project.id
            );
            let revision = repo::head(&root)?;
            let config = root.join(CONFIG);
            let config = if config.try_exists()? {
                ensure!(config.canonicalize()? == config, "Configuración enlazada");
                let bytes = read_file(&config, 1024 * 1024)?;
                scan_json(&root, &serde_json::from_slice::<serde_json::Value>(&bytes)?)?;
                Some(Blob::new(&bytes))
            } else {
                None
            };
            scan_json(&root, &project)?;
            let code = if scope.code {
                let work = workspace(db)?;
                Some(repo::capture(
                    work.dir.path(),
                    &root,
                    &scope.extra,
                    &revision,
                )?)
            } else {
                None
            };
            ensure!(
                store.project_root(project.id)? == root,
                legion::ProjectIdentityConflict
            );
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
// Cold readers can overlap. Keep the marker locked until TempDir has
// removed the job. A crashed process releases its lock automatically.
struct BackupJob {
    dir: tempfile::TempDir,
    _lock: fs::File,
}
fn workspace(db: &Path) -> Result<BackupJob> {
    let db = db.canonicalize()?;
    let dir = db.with_file_name(format!(
        ".legion-backup-{}",
        &hash(db.as_os_str().as_encoded_bytes())[..24]
    ));
    #[cfg(unix)]
    legion_client::unix::private_dir(&dir)?;
    #[cfg(not(unix))]
    fs::create_dir_all(&dir)?;
    for item in fs::read_dir(&dir)? {
        let item = item?;
        let path = item.path();
        if !item.file_name().to_string_lossy().starts_with("job-") {
            continue;
        }
        let kind = match item.file_type() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            result => result?,
        };
        if kind.is_dir()
            && let Ok(marker) = legion::local::regular(&path.join(".legion-work"))
            && marker.metadata()?.len() == 0
            && marker.try_lock().is_ok()
            && let Err(e) = fs::remove_dir_all(path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e.into());
        }
    }
    let dir = tempfile::Builder::new().prefix("job-").tempdir_in(dir)?;
    // Publish only after locking so a concurrent sweep cannot steal a new job.
    let marker = NamedTempFile::new_in(dir.path())?;
    marker.as_file().try_lock()?;
    let lock = marker.persist_noclobber(dir.path().join(".legion-work"))?;
    Ok(BackupJob { dir, _lock: lock })
}
fn scan_json(root: &Path, value: &impl Serialize) -> Result<()> {
    // Separate fields and scan decoded text too, including embedded newlines.
    let json = serde_json::to_value(value)?;
    let mut data = Zeroizing::new(serde_json::to_vec_pretty(&json)?);
    fn append(v: &serde_json::Value, out: &mut Vec<u8>) {
        match v {
            serde_json::Value::String(s) => {
                out.push(b'\n');
                out.extend_from_slice(s.as_bytes());
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| append(x, out)),
            serde_json::Value::Object(o) => o.values().for_each(|x| append(x, out)),
            _ => {}
        }
    }
    append(&json, &mut data);
    repo::scan(&["stdin"], root, Some(&data))
}
fn cipher(file: &Path) -> Result<XChaCha20Poly1305> {
    let mut raw = Zeroizing::new(Vec::with_capacity(33));
    legion::local::private(file)?
        .take(33)
        .read_to_end(&mut raw)?;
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
    let mut plain = Zeroizing::new(read_file(file, MAX + MAGIC.len() + 40)?);
    let aad: &[u8] = if plain.starts_with(MAGIC) {
        MAGIC
    } else {
        ensure!(plain.starts_with(LEGACY), "Formato o versión no compatible");
        &[]
    };
    let n = MAGIC.len();
    ensure!(plain.len() >= n + 40, "Paquete truncado");
    let nonce = XNonce::clone_from_slice(&plain[n..n + 24]);
    plain.drain(..n + 24);
    cipher
        .decrypt_in_place(&nonce, aad, &mut *plain)
        .map_err(|_| anyhow::anyhow!("Clave incorrecta o copia dañada"))?;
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
    let mut bytes = Zeroizing::new(serde_json::to_vec(package)?);
    ensure!(bytes.len() <= MAX, "El paquete supera 128 MiB");
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let expected = hash(&bytes);
    cipher
        .encrypt_in_place(&nonce, MAGIC, &mut *bytes)
        .map_err(|_| anyhow::anyhow!("Fallo de cifrado"))?;
    let mut temp = NamedTempFile::new_in(dest)?;
    temp.write_all(MAGIC)?;
    temp.write_all(&nonce)?;
    temp.write_all(&bytes)?;
    drop(bytes);
    temp.as_file().sync_all()?;
    ensure!(
        open(temp.path(), cipher)?.1 == expected,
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
// None means a verified recent package exists. Filename timestamps
// determine read order only. Retention uses authenticated metadata.
fn previous(
    dest: &Path,
    tag: &str,
    cipher: &XChaCha20Poly1305,
    time: u64,
    interval: u64,
) -> Result<Option<Vec<(u64, PathBuf)>>> {
    let prefix = format!("legion-{tag}-");
    let mut candidates = Vec::new();
    for file in fs::read_dir(dest)? {
        let file = file?;
        let name = file.file_name();
        let name = name.to_string_lossy();
        if let Some(rest) = name
            .strip_prefix(&prefix)
            .and_then(|s| s.strip_suffix(".daedalus"))
        {
            let hint = rest.split('-').next().and_then(|s| s.parse::<u64>().ok());
            candidates.push((std::cmp::Reverse(hint), file.path()));
        }
    }
    candidates.sort_unstable();
    let mut list = vec![];
    for (_, path) in candidates {
        if let Ok((old, _)) = open(&path, cipher)
            && old.scope == tag
        {
            if old.created <= time && time - old.created < interval {
                return Ok(None);
            }
            list.push((old.created, path));
        }
    }
    Ok(Some(list))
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
    let mut store = Store::open_catalog(db)?;
    let canonical = root.canonicalize()?;
    if let Some((id, _)) = store
        .projects()?
        .into_iter()
        .find(|(_, path)| path == &canonical)
        && store.select_project(id.parse()?)?
        && store.imported(&identity)?
    {
        println!("Copia ya importada · {}", store.project_id());
        return Ok(());
    }
    let stage = if code || config {
        ensure!(
            root.read_dir()?.next().is_none(),
            "Se requiere una carpeta de destino vacía"
        );
        let parent = root.parent().context("Destino no permitido")?;
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let tmp = builder.tempdir_in(parent)?;
        if code {
            let work = workspace(db)?;
            repo::unpack(
                work.dir.path(),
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
    let result = store.import_staged(
        Some(root),
        stage.as_ref().map(|dir| dir.path()),
        &e.project,
        &identity,
        fork,
        || {
            if let Some(tmp) = &stage {
                ensure!(root.read_dir()?.next().is_none(), "Destino modificado");
                fs::rename(tmp.path(), root)?;
                installed = true;
            }
            Ok(())
        },
    );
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
    println!(
        "Delegación manual. Para reactivarla, revisa el equipo y ejecuta cycle policy auto, propose o adaptive con un permiso nuevo de --issue-cycle run."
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
                | Cmd::Links
                | Cmd::Move { .. }
                | Cmd::Bind { .. }
                | Cmd::Separate { .. }
                | Cmd::Preview(Scope { all: true, .. })
                | Cmd::Create {
                    scope: Scope { all: true, .. },
                    ..
                } => Store::open_catalog(db)?,
                _ => Store::open(db, project)?,
            };
            match action {
                Cmd::List => super::show(&store.projects()?),
                Cmd::Links => super::show(&store.project_links()?),
                Cmd::Move { id } => {
                    super::show(&store.resolve_project(id, project, ProjectDecision::Move)?)
                }
                Cmd::Bind { id } => {
                    super::show(&store.resolve_project(id, project, ProjectDecision::Bind)?)
                }
                Cmd::Separate { id } => {
                    super::show(&store.resolve_project(id, project, ProjectDecision::Separate)?)
                }
                Cmd::Preview(scope) => {
                    let p = Package::capture(db, &store, &scope)?;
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
                    let cipher = cipher(&key_file)?;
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
                    let time = now()?;
                    let old = if scheduled {
                        let Some(old) =
                            previous(&dest, &tag, &cipher, time, u64::from(every_hours) * 3600)?
                        else {
                            println!("Ya existe una copia reciente verificada.");
                            return Ok(());
                        };
                        old
                    } else {
                        vec![]
                    };
                    let mut p = Package::capture(db, &store, &scope)?;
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

#[test]
fn legacy_and_current_restore_are_atomic() -> Result<()> {
    let dir = legion::local::scratch()?;
    let key = dir.path().join("key");
    keygen(&key)?;
    let c = cipher(&key)?;
    let package = Package {
        version: 1,
        created: 1,
        scope: "fixture".into(),
        entries: vec![Entry {
            project: Store::open(Path::new(":memory:"), dir.path())?
                .export(false)?
                .pop()
                .unwrap()
                .1,
            revision: None,
            config: None,
            code: None,
        }],
    };
    let mut body = serde_json::to_vec(&package)?;
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    c.encrypt_in_place(&nonce, b"", &mut body).unwrap();
    let path = dir.path().join("legacy");
    fs::write(&path, [LEGACY, &nonce, &body].concat())?;
    let (old, digest) = open(&path, &c)?;
    save(&old, dir.path(), &c)?;
    let current = previous(dir.path(), "fixture", &c, 0, 0)?
        .unwrap()
        .pop()
        .unwrap()
        .1;
    assert_eq!(open(&current, &c)?.1, digest);
    let mut bytes = fs::read(&current)?;
    bytes[..MAGIC.len()].copy_from_slice(LEGACY);
    fs::write(&current, bytes)?;
    assert!(open(&current, &c).is_err());
    let mut db = Store::open_catalog(Path::new(":memory:"))?;
    let project = &old.entries[0].project;
    assert!(
        db.import_into(Some(dir.path()), project, &digest, false, || bail!(
            "fallo simulado"
        ))
        .is_err()
    );
    assert!(db.projects()?.is_empty());
    assert!(db.import_into(Some(dir.path()), project, &digest, false, || Ok(()))?);
    assert!(
        !db.import_into(Some(dir.path()), project, &digest, false, || bail!(
            "repetido"
        ))?
    );
    Ok(())
}

#[test]
fn abandoned_backup_is_reclaimed_only_for_its_catalog() -> Result<()> {
    let dir = legion::local::scratch()?;
    let db = dir.path().join("db");
    let other = dir.path().join("other");
    fs::write(&db, [])?;
    fs::write(&other, [])?;
    let live = workspace(&db)?;
    let sentinel = live.dir.path().join("live");
    fs::write(&sentinel, "still in use")?;
    let orphan = workspace(&db)?.dir.keep();
    fs::write(orphan.join("fixture"), "data")?;
    let unrelated = orphan.parent().unwrap().join("job-unrelated");
    fs::create_dir(&unrelated)?;
    let _peer = workspace(&other)?;
    assert!(orphan.exists());
    let _next = workspace(&db)?;
    assert!(!orphan.exists() && unrelated.exists());
    assert_eq!(fs::read_to_string(sentinel)?, "still in use");
    Ok(())
}

#[test]
fn verified_recent_backup_short_circuits_history() -> Result<()> {
    use std::time::Instant;
    let dir = legion::local::scratch()?;
    let path = dir.path();
    let key = path.join("key");
    keygen(&key)?;
    let c = cipher(&key)?;
    let mut package = Package {
        version: 1,
        created: 0,
        scope: "fixture".into(),
        entries: vec![Entry {
            project: Store::open(Path::new(":memory:"), path)?
                .export(false)?
                .pop()
                .unwrap()
                .1,
            revision: None,
            config: None,
            code: None,
        }],
    };
    for day in 1..=30 {
        package.created = day * 86400;
        save(&package, path, &c)?;
    }
    let time = package.created;
    let start = Instant::now();
    let history = previous(path, "fixture", &c, time, 0)?.unwrap();
    let full = start.elapsed();
    assert_eq!(history.len(), 30);
    let start = Instant::now();
    assert!(previous(path, "fixture", &c, time, 3600)?.is_none());
    eprintln!(
        "30 encrypted packages, full {full:?}, recent {:?}",
        start.elapsed()
    );
    // Neither a forged timestamp nor a future or foreign package may suppress a backup.
    fs::write(path.join("legion-fixture-9999999-bad.daedalus"), "bad")?;
    package.created = time + 7200;
    save(&package, path, &c)?;
    package.created = time + 3600;
    package.scope = "other".into();
    save(&package, path, &c)?;
    let other = previous(path, "other", &c, time, 0)?
        .unwrap()
        .pop()
        .unwrap()
        .1;
    fs::rename(other, path.join("legion-fixture-9999998-other.daedalus"))?;
    assert_eq!(
        previous(path, "fixture", &c, time + 3600, 3600)?
            .unwrap()
            .len(),
        31
    );
    assert!(previous(path, "fixture", &c, time, 3600)?.is_none());
    Ok(())
}

#[test]
fn concurrent_jobs_keep_their_own_files() -> Result<()> {
    let dir = legion::local::scratch()?;
    let db = dir.path().join("db");
    fs::write(&db, [])?;
    let parent = workspace(&db)?;
    let sentinel = parent.dir.path().join("sentinel");
    fs::write(&sentinel, "active")?;
    std::thread::scope(|scope| -> Result<()> {
        let mut jobs = vec![];
        for _ in 0..4 {
            jobs.push(scope.spawn(|| -> Result<()> {
                for _ in 0..12 {
                    let job = workspace(&db)?;
                    let file = job.dir.path().join("scratch");
                    fs::write(&file, "local")?;
                    std::thread::yield_now();
                    assert_eq!(fs::read_to_string(file)?, "local");
                }
                Ok(())
            }));
        }
        for job in jobs {
            job.join().unwrap()?;
        }
        Ok(())
    })?;
    assert_eq!(fs::read_to_string(sentinel)?, "active");
    Ok(())
}
