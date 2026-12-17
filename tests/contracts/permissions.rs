use super::*;
#[test]
#[ignore = "Requiere procesos y sockets Unix reales fuera del verificador aislado. Usar --include-ignored."]
fn ticket_is_one_use_and_cannot_grant_apply() {
    let h = host();
    let mut req = json!({"op":"negotiate","requested":{"engine":["tasks","terminal"],"desktop":["reveal"],"permissions":{"approve":true,"apply":true,"publish":true}}});
    let mut plain = h.raw();
    let denied = plain.call(req.clone());
    assert_eq!(denied["granted"]["permissions"]["approve"], false);
    let p = Uuid::new_v4();
    let t = Uuid::new_v4();
    let approve = json!({"op":"approve","project":p,"task":t});
    assert_eq!(plain.call(approve.clone())["code"], "permission_denied");
    assert!(!h.dir.path().join("diagnostics.sqlite3").exists());
    req["proof"] = json!(h.ticket);
    let mut trusted = h.raw();
    let ready = trusted.call(req.clone());
    assert_eq!(
        ready["granted"]["permissions"],
        json!({"approve":true,"apply":false,"commit":false,"publish":false})
    );
    assert_eq!(ready["granted"]["desktop"], json!([]));
    assert_eq!(ready["granted"]["engine"], json!(["tasks"]));
    assert_eq!(h.raw().call(req)["code"], "permission_denied");
    assert_eq!(
        trusted.call(json!({"op":"apply","project":p,"task":t}))["code"],
        "permission_denied"
    );
    plain.call(json!({"op":"start","project":p,"thread":Uuid::new_v4(),"task":t}));
    let mut result = plain.call(json!({"op":"watch","project":p,"task":t,"after":0}));
    while result["type"] == "event" {
        result = plain.read();
    }
    assert_eq!(result["type"], "end");
    assert_eq!(plain.call(approve.clone())["code"], "permission_denied");
    assert_eq!(trusted.call(approve.clone())["type"], "accepted");
    assert_eq!(trusted.call(approve)["code"], "not_completed");
}
