use super::*;
#[test]
#[ignore = "Requiere procesos y sockets Unix reales fuera del verificador aislado. Usar --include-ignored."]
fn reject_before_database_open() {
    let h = host();
    let start = json!({"op":"start","project":Uuid::new_v4(),"thread":Uuid::new_v4(),"task":Uuid::new_v4()});
    assert_eq!(
        h.raw().version(json!({"op":"hello"}), 2)["code"],
        "incompatible_version"
    );
    assert_eq!(h.raw().call(start.clone())["code"], "hello_required");
    let mut client = h.raw();
    let ready = client
        .call(json!({"op":"negotiate","requested":{"desktop":["computer_use"],"engine":["git"]}}));
    assert_eq!(ready["capabilities"], json!([]));
    assert_eq!(client.call(start)["code"], "permission_denied");
    assert_eq!(
        client.call(json!({"op":"hello"}))["code"],
        "already_negotiated"
    );
    assert!(!h.dir.path().join("diagnostics.sqlite3").exists());
}
