//! D-019.1. No provider process, network connection or API credentials.
use super::*;
use legion_protocol::{
    ErrorCode as E,
    providers::{BUILTIN, Catalog, Delivery, Evidence, Role, Tools, Usage},
};

#[test]
fn catalog_wire_format_is_bounded_and_fail_closed() {
    let mut bytes = vec![];
    send(
        &mut bytes,
        &Response {
            version: legion_protocol::VERSION,
            request: Some(Uuid::new_v4()),
            result: legion_protocol::Reply::Providers {
                catalog: BUILTIN.clone(),
            },
        },
    )
    .unwrap();
    let mut wire = serde_json::to_value(&*BUILTIN).unwrap();
    assert_eq!(wire["schema"], "v1");
    assert_eq!(wire["profiles"]["claude"]["delivery"], "text_delta");
    assert_eq!(
        serde_json::from_value::<Catalog>(wire.clone()).unwrap(),
        *BUILTIN
    );
    for (field, bad) in [
        ("delivery", json!("unknown")),
        ("allow_commit", json!(true)),
        ("chat_efforts", json!(["extreme"])),
    ] {
        let mut v = wire.clone();
        v["profiles"]["codex"][field] = bad;
        assert!(serde_json::from_value::<Catalog>(v).is_err());
    }
    wire["schema"] = json!("v2");
    assert!(serde_json::from_value::<Catalog>(wire).is_err());
    assert!(
        serde_json::from_value::<legion_protocol::Command>(
            json!({"op":"providers","profile":{"assign":true}})
        )
        .is_err()
    );
}

#[test]
fn delivery_effort_and_usage_are_independent() {
    for (id, delivery) in [
        ("claude", Delivery::TextDelta),
        ("opencode", Delivery::TextBlock),
        ("codex", Delivery::Message),
    ] {
        let p = BUILTIN.require(id, Role::Chat).unwrap();
        assert_eq!(p.delivery, delivery);
        assert_eq!(p.usage, Usage::Reported);
        assert_eq!(p.evidence, Evidence::SimulatedCli);
        assert!(p.resume_from_log && p.cancel_turn);
        for effort in ["low", "medium", "high"] {
            p.check_chat(Some(effort)).unwrap();
        }
        assert_eq!(p.check_chat(Some("max")), Err(E::InvalidRequest));
    }
    let cabra = BUILTIN.require("cabra", Role::Chat).unwrap();
    assert_eq!(cabra.usage, Usage::NotMetered);
    assert_eq!(cabra.check_chat(Some("low")), Err(E::InvalidRequest));
    assert_eq!(
        BUILTIN.require("antigravity", Role::Direct).unwrap().usage,
        Usage::Unknown
    );
    for id in ["antigravity", "ollama"] {
        assert_eq!(BUILTIN.require(id, Role::Chat), Err(E::UnsupportedRole));
    }
    assert_eq!(
        BUILTIN.require("absent", Role::Chat),
        Err(E::UnknownProvider)
    );
}

#[test]
fn goat_roles_depend_on_capabilities_not_names_or_provider_claims() {
    let mut c = BUILTIN.clone();
    let mut profile = c.profiles["cabra"].clone();
    assert!(!profile.supports(Role::ToolCoordinator));
    profile.assign = true;
    profile.review = true;
    profile.tools = Tools::Legion;
    c.profiles.insert("offline-test".into(), profile.clone());
    assert!(c.require("offline-test", Role::ToolCoordinator).is_ok());
    assert_eq!(
        c.check_cycle("offline-test", "offline-test"),
        Err(E::UnsupportedRole)
    );
    profile.propose_edits = true;
    c.profiles.insert("offline-test".into(), profile.clone());
    assert!(c.check_cycle("offline-test", "offline-test").is_ok());
    profile.evidence = Evidence::SimulatedCli;
    assert!(!profile.supports(Role::ToolCoordinator));
    profile.evidence = Evidence::Pending;
    assert!(!profile.supports(Role::Chat));
    assert!(!profile.supports(Role::Executor));
    assert!(
        !BUILTIN
            .profiles
            .values()
            .any(|p| p.supports(Role::ToolCoordinator))
    );
}

#[test]
fn fixed_cycles_check_both_roles_and_the_project_allowlist() {
    let mode = legion::Mode::Team {
        team: legion::Team {
            default_worker: None,
            coordinator: "opencode".into(),
            role: legion::Role::CoordinateOnly,
            workers: vec!["codex".into()],
        },
    };
    assert!(legion_runtime::check_cycle_roles(&mode, true, Some("codex")).is_ok());
    assert_eq!(
        legion_runtime::check_cycle_roles(&mode, true, Some("claude")),
        Err(E::PermissionDenied)
    );
    assert_eq!(
        legion_runtime::check_cycle_roles(&mode, true, Some("opencode")),
        Err(E::PermissionDenied)
    );
    assert_eq!(
        BUILTIN.check_cycle("antigravity", "claude"),
        Err(E::UnsupportedRole)
    );
    assert!(BUILTIN.require("claude", Role::Reviewer).is_ok());
    assert!(BUILTIN.check_cycle("opencode", "claude").is_ok());
}

#[test]
#[ignore = "Unix sockets and both debug binaries"]
fn discovery_is_read_only_scoped_and_identical_over_ipc() {
    let h = host();
    let request = json!({"op":"providers"});
    assert_eq!(h.raw().call(request.clone())["code"], "hello_required");
    assert_eq!(
        h.connect().call(request.clone())["code"],
        "permission_denied"
    );
    let mut c = h.raw();
    let ready=c.call(json!({"op":"negotiate","requested":{"engine":["providers","run_cycles","external_chat"],"permissions":{"approve":true,"apply":true}}}));
    assert_eq!(
        ready["capabilities"],
        json!(["providers.list", "providers.check"])
    );
    assert_eq!(ready["granted"]["engine"], json!(["providers"]));
    assert_eq!(ready["granted"]["permissions"]["approve"], false);
    assert_eq!(ready["granted"]["permissions"]["apply"], false);
    assert_eq!(
        c.call(json!({"op":"project_open","root":h.dir.path()}))["code"],
        "permission_denied"
    );
    let probe =
        json!({"op":"provider_check","query":{"adapter":"codex","role":"chat","model":"--flag"}});
    assert_eq!(h.connect().call(probe.clone())["code"], "permission_denied");
    assert_eq!(c.call(probe)["code"], "invalid_request");
    let catalog = c.call(request)["catalog"].clone();
    assert_eq!(catalog, serde_json::to_value(&*BUILTIN).unwrap());
    for remote in [false, true] {
        let run = |args: &[&str]| {
            let mut cmd = cli::cli(&h);
            if remote {
                cmd.arg("--host-profile").arg(h.dir.path());
            }
            let out = cmd.arg("providers").args(args).output().unwrap();
            assert!(out.status.success(), "{:?}", out.stderr);
            serde_json::from_slice::<Value>(&out.stdout).unwrap()
        };
        assert_eq!(
            run(&["cabra", "--check"]),
            json!({"runtime":"builtin","model":"not_requested"})
        );
        assert_eq!(run(&[]), catalog);
        assert_eq!(
            run(&["--role", "executor"]),
            json!(["api", "claude", "codex", "opencode"])
        );
        assert_eq!(run(&["--role", "tool_coordinator"]), json!([]));
        assert_eq!(run(&["codex"]), catalog["profiles"]["codex"]);
    }
    assert!(!h.dir.path().join("legion.sqlite3").exists());
    assert!(!h.dir.path().join("diagnostics.sqlite3").exists());
}

#[test]
fn passive_checks_fail_closed_before_discovery() {
    use legion_protocol::providers::Probe;
    for (id, role, model, effort, expected) in [
        ("ollama", Role::Chat, None, None, E::UnsupportedRole),
        (
            "claude",
            Role::ToolCoordinator,
            None,
            None,
            E::UnsupportedRole,
        ),
        (
            "opencode",
            Role::Chat,
            Some("other/model"),
            None,
            E::InvalidRequest,
        ),
        (
            "codex",
            Role::Chat,
            Some("ok"),
            Some("max"),
            E::InvalidRequest,
        ),
        (
            "cabra",
            Role::Chat,
            Some("external"),
            None,
            E::InvalidRequest,
        ),
        (
            "claude",
            Role::Executor,
            None,
            Some("low"),
            E::InvalidRequest,
        ),
        (
            "antigravity",
            Role::Direct,
            Some("x"),
            None,
            E::InvalidRequest,
        ),
    ] {
        let q = Probe {
            adapter: id.into(),
            role,
            model: model.map(String::from),
            effort: effort.map(String::from),
        };
        assert_eq!(legion_runtime::adapters::inspect(&q).unwrap_err(), expected);
    }
}

#[test]
fn team_selection_never_guesses_or_promotes_a_launcher() {
    use legion_runtime::{
        check_cycle_roles,
        routing::{plan, validate},
    };
    let team = |workers: &[&str], default: Option<&str>| legion::Mode::Team {
        team: legion::Team {
            coordinator: "opencode".into(),
            role: legion::Role::CoordinateOnly,
            workers: workers.iter().map(|w| w.to_string()).collect(),
            default_worker: default.map(String::from),
        },
    };
    let empty = team(&["antigravity", "deepseek"], None);
    assert_eq!(plan(&empty).unwrap().blocked, Some("no_eligible_executor"));
    assert_eq!(
        check_cycle_roles(&empty, true, None),
        Err(E::PermissionDenied)
    );
    let one = team(&["codex", " Codex ", "deepseek"], None);
    assert_eq!(check_cycle_roles(&one, true, None).unwrap(), "codex");
    let ambiguous = team(&["codex", "claude"], None);
    assert_eq!(plan(&ambiguous).unwrap().blocked, Some("choose_worker"));
    assert_eq!(
        check_cycle_roles(&ambiguous, true, None),
        Err(E::InvalidRequest)
    );
    let preferred = team(&[" CoDeX ", "claude"], Some(" CODEX "));
    assert_eq!(plan(&preferred).unwrap().selected.as_deref(), Some("codex"));
    assert_eq!(
        validate(&team(&["codex"], Some("  "))),
        Err(E::InvalidRequest)
    );
    assert_eq!(
        validate(&team(&["codex"], Some(" OpenCode "))),
        Err(E::InvalidRequest)
    );
    assert_eq!(check_cycle_roles(&preferred, true, None).unwrap(), "codex");
    assert_eq!(
        check_cycle_roles(&preferred, true, Some("claude")).unwrap(),
        "claude"
    );
    assert_eq!(
        validate(&team(&["claude"], Some("codex"))),
        Err(E::InvalidRequest)
    );
    assert_eq!(
        validate(&team(&["deepseek"], Some("deepseek"))),
        Err(E::UnsupportedRole)
    );
    assert_eq!(
        BUILTIN.require("deepseek", Role::Direct).unwrap().evidence,
        Evidence::LauncherOnly
    );
    assert_eq!(
        BUILTIN.require("deepseek", Role::Chat),
        Err(E::UnsupportedRole)
    );
}
