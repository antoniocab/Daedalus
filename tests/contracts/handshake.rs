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

#[test]
fn error_code_wire_contract() {
    use legion_protocol::{ErrorCode, Reply};

    let cases = [
        (ErrorCode::InvalidRequest, "invalid_request"),
        (ErrorCode::IncompatibleVersion, "incompatible_version"),
        (ErrorCode::AlreadyNegotiated, "already_negotiated"),
        (ErrorCode::HelloRequired, "hello_required"),
        (ErrorCode::PermissionDenied, "permission_denied"),
        (ErrorCode::InvalidCursor, "invalid_cursor"),
        (ErrorCode::TaskConflict, "task_conflict"),
        (ErrorCode::UnknownTask, "unknown_task"),
        (ErrorCode::NotActive, "not_active"),
        (ErrorCode::NotCompleted, "not_completed"),
        (ErrorCode::ProfileBusy, "profile_busy"),
        (ErrorCode::UnknownProject, "unknown_project"),
        (ErrorCode::InvalidTransition, "invalid_transition"),
        (ErrorCode::StorageError, "storage_error"),
        (ErrorCode::MemoryConflict, "memory_conflict"),
        (ErrorCode::ClockStartFailed, "clock_start_failed"),
        (ErrorCode::PatchConflict, "patch_conflict"),
        (ErrorCode::ApprovalRequired, "approval_required"),
        (ErrorCode::OperationUncertain, "operation_uncertain"),
        (ErrorCode::InternalError, "internal_error"),
    ];

    for (code, wire) in cases {
        assert_eq!(code.as_str(), wire);
        assert_eq!(code.to_string(), wire);

        let reply = Reply::error(code);
        let expected_json = format!(r#"{{"type":"error","code":"{wire}"}}"#);
        assert_eq!(serde_json::to_string(&reply).unwrap(), expected_json);

        let decoded: Reply = serde_json::from_str(&expected_json).unwrap();
        match decoded {
            Reply::Error { code: decoded_code } => assert_eq!(decoded_code, code),
            _ => panic!("expected Reply::Error"),
        }
    }
}
