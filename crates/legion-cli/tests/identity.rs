use anyhow::Result;
use legion::Store;
use legion_client::profile::DatabaseLease;
use std::{fs, path::Path, process::Command};

#[test]
fn explicit_link_decisions_require_an_idle_profile() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("catalog.db");
    let root = dir.path().join("project");
    let saved = dir.path().join("saved");
    fs::create_dir(&root)?;
    let id = Store::open(&db, &root)?.project_id().to_owned();
    fs::rename(&root, &saved)?;
    fs::create_dir(&root)?;
    let cli = |project: &Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_legion"))
            .arg("--db")
            .arg(&db)
            .arg("--project")
            .arg(project)
            .arg("backup")
            .args(args)
            .output()
    };
    let links = cli(&root, &["links"])?;
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&links.stdout)?[0]["status"],
        "replaced"
    );
    for lease in [DatabaseLease::host, DatabaseLease::cold] {
        let _guard = lease(&db)?;
        for (dir, action) in [(&root, "bind"), (&root, "separate"), (&saved, "move")] {
            let denied = cli(dir, &[action, &id])?;
            assert!(!denied.status.success());
            assert!(String::from_utf8_lossy(&denied.stderr).contains("profile_busy"));
        }
    }
    assert!(cli(&root, &["separate", &id])?.status.success());
    assert_ne!(Store::open(&db, &root)?.project_id(), id);
    assert!(cli(&saved, &["move", &id])?.status.success());
    assert_eq!(Store::open(&db, &saved)?.project_id(), id);
    fs::rename(&saved, dir.path().join("previous"))?;
    fs::create_dir(&saved)?;
    assert!(cli(&saved, &["bind", &id])?.status.success());
    assert_eq!(Store::open(&db, &saved)?.project_id(), id);
    Ok(())
}
