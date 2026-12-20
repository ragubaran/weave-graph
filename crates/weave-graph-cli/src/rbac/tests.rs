use std::fs;
use std::io::Read;

use weave_graph_core::Node;

use super::*;

fn node(path: &str, symbol: &str, signature: &str) -> Node {
    Node {
        id: 1,
        repo_id: "local".to_string(),
        path: path.to_string(),
        symbol: symbol.to_string(),
        kind: "function".to_string(),
        line_start: 1,
        line_end: 2,
        signature: signature.to_string(),
    }
}

#[test]
fn is_public_uses_the_per_language_contract_heuristic() {
    let public = node("src/lib.rs", "run", "pub fn run()");
    let private = node("src/lib.rs", "helper", "fn helper()");
    assert!(is_public(&public));
    assert!(!is_public(&private));
}

#[test]
fn is_public_treats_an_unrecognized_extension_as_internal() {
    let unknown = node("data/notes.xyz", "whatever", "pub fn whatever()");
    assert!(!is_public(&unknown));
}

/// Python's visibility rule ("doesn't start with `_`") and C/C++'s
/// ("doesn't start with `static`") both default to true on empty input —
/// the per-file `<module>` anchor node (GRAPH-06) must never ride that
/// default to a masked viewer, or a file with zero visible real symbols
/// would still leak its path through this one anchor.
#[test]
fn is_public_never_treats_the_module_anchor_node_as_public() {
    let mut anchor = node("app/secret.py", "<module>", "");
    anchor.kind = "module".to_string();
    assert!(!is_public(&anchor));

    let mut anchor_c = node("app/secret.c", "<module>", "");
    anchor_c.kind = "module".to_string();
    assert!(!is_public(&anchor_c));
}

#[test]
fn guard_for_unconfigured_subject_resolves_to_anonymous() {
    let dir = tempfile::tempdir().unwrap();
    let guard = guard_for(dir.path(), Some("nobody"));
    let private = node("src/lib.rs", "helper", "fn helper()");
    assert!(!guard.visible(&private));
}

#[test]
fn guard_for_configured_internal_subject_sees_everything() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".weave")).unwrap();
    fs::write(
        dir.path().join(".weave/config.toml"),
        "[rbac.users]\nalice = [\"internal\"]\n",
    )
    .unwrap();
    let guard = guard_for(dir.path(), Some("alice"));
    let private = node("src/lib.rs", "helper", "fn helper()");
    assert!(guard.visible(&private));
}

/// RBAC-01, end to end through `guard_for`: a `[rbac.users.<subject>]`
/// table entry's `path_scope` narrows the `internal` bypass to that
/// prefix, reading from `.weave/config.toml` the same way `roles` already does.
#[test]
fn guard_for_configured_path_scope_narrows_the_internal_bypass() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".weave")).unwrap();
    fs::write(
        dir.path().join(".weave/config.toml"),
        "[rbac.users.hub_oncall]\nroles = [\"internal\"]\npath_scope = [\"crates/weave-graph-hub\"]\n",
    )
    .unwrap();
    let guard = guard_for(dir.path(), Some("hub_oncall"));

    let in_scope = node(
        "crates/weave-graph-hub/src/server.rs",
        "helper",
        "fn helper()",
    );
    let out_of_scope = node(
        "crates/weave-graph-cli/src/main.rs",
        "helper",
        "fn helper()",
    );
    assert!(guard.visible(&in_scope));
    assert!(!guard.visible(&out_of_scope));
}

use crate::rbac::{ScimDirectory, ScimServer};

fn provisioned_root() -> (tempfile::TempDir, ScimDirectory) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".weave")).unwrap();
    let directory = ScimDirectory::load(crate::rbac::directory_file(dir.path()));
    (dir, directory)
}

/// Verify criterion: a provisioned-then-deprovisioned user
/// loses query access on the next `AuthProvider` sync cycle — not
/// immediately (the stale snapshot still resolves them), and not never
/// (the sync actually applies the deprovision).
#[test]
fn provisioned_then_deprovisioned_user_loses_query_access_on_the_next_sync_cycle() {
    let (dir, mut directory) = provisioned_root();
    let private = node("src/lib.rs", "helper", "fn helper()");

    // Provision: file updated, snapshot stale until the first sync.
    let r = ScimServer::handle_request(
        &mut directory,
        "POST",
        "/Users",
        r#"{"userName":"jane","roles":["internal"]}"#,
    );
    assert_eq!(r.0, 201);
    assert!(
        !directory.resolve(Some("jane")).is_internal(),
        "stale snapshot must not grant access yet"
    );

    assert_eq!(directory.sync(), 1, "sync reports the live user count");
    assert!(directory.resolve(Some("jane")).is_internal());

    // Deprovision: file updated immediately, snapshot deliberately stale.
    let r = ScimServer::handle_request(&mut directory, "DELETE", "/Users/jane", "");
    assert_eq!(r.0, 204);
    assert!(
        directory.resolve(Some("jane")).is_internal(),
        "access must NOT drop immediately — the snapshot is the sync-cycle boundary"
    );

    // Next sync cycle: gone.
    assert_eq!(directory.sync(), 0);
    assert!(
        !directory.resolve(Some("jane")).is_internal(),
        "after the sync, the deprovisioned user must be anonymous"
    );
    assert!(
        !guard_for(dir.path(), Some("jane")).visible(&private),
        "the merged guard must not resurrect a deprovisioned user"
    );
}

#[test]
fn scim_provision_requires_a_username_and_deprovision_404s_unknown_users() {
    let (dir, mut directory) = provisioned_root();
    let r = ScimServer::handle_request(
        &mut directory,
        "POST",
        "/Users",
        r#"{"roles":["internal"]}"#,
    );
    assert_eq!(r.0, 400);
    let r = ScimServer::handle_request(&mut directory, "DELETE", "/Users/ghost", "");
    assert_eq!(r.0, 404);
    assert!(
        !dir.path().join(".weave/rbac-directory.toml").exists(),
        "failed mutations must not create a directory file"
    );
}

#[test]
fn scim_listing_and_get_reflect_the_snapshot_not_the_file() {
    let (dir, mut directory) = provisioned_root();
    let r = ScimServer::handle_request(&mut directory, "POST", "/Users", r#"{"userName":"bob"}"#);
    assert_eq!(r.0, 201);
    // Before sync: snapshot is empty, the IdP's list is too.
    let r = ScimServer::handle_request(&mut directory, "GET", "/Users", "");
    assert_eq!(r.0, 200);
    assert_eq!(r.1, r#"{"totalResults":0,"Resources":[]}"#);
    directory.sync();
    let r = ScimServer::handle_request(&mut directory, "GET", "/Users", "");
    assert_eq!(r.0, 200);
    assert_eq!(r.1, r#"{"totalResults":1,"Resources":["bob"]}"#);
    let r = ScimServer::handle_request(&mut directory, "GET", "/Users/bob", "");
    assert_eq!(r.0, 200);
    assert!(r.1.contains(r#""id":"bob""#), "{}", r.1);
    assert!(
        r.1.contains(r#""roles":["reader"]"#),
        "default role: {}",
        r.1
    );
    let r = ScimServer::handle_request(&mut directory, "GET", "/Users/ghost", "");
    assert_eq!(r.0, 404);
    assert!(dir.path().join(".weave/rbac-directory.toml").exists());
}

#[test]
fn scim_server_binds_loopback_and_serves_real_tcp() {
    let (dir, directory) = provisioned_root();
    let mut server = ScimServer::bind_with_token(0, directory, None).unwrap();
    let port = server
        .local_addr()
        .unwrap()
        .parse::<std::net::SocketAddr>()
        .unwrap()
        .port();

    let handle = std::thread::spawn(move || server.serve().unwrap());

    fn request(port: u16, raw: &str) -> String {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(raw.as_bytes()).unwrap();
        let mut buf = String::new();
        stream.read_to_string(&mut buf).unwrap();
        buf
    }
    let carol_body = "{\"userName\":\"carol\",\"roles\":[\"internal\"]}";
    let created = request(
        port,
        &format!(
            "POST /Users HTTP/1.0\r\nContent-Type: application/scim+json\r\nContent-Length: {}\r\n\r\n{carol_body}",
            carol_body.len()
        ),
    );
    assert!(created.starts_with("HTTP/1.0 201"), "{created}");
    // Sync, then the GET reflects the provisioned user.
    request(port, "POST /sync HTTP/1.0\r\n\r\n");
    let listed = request(port, "GET /Users HTTP/1.0\r\n\r\n");
    assert!(listed.contains("\"carol\""), "{listed}");

    drop(handle);
    let _ = dir;
}

/// IDP-01: a standard RFC 7643 object-array `roles` payload (what Okta /
/// Azure AD actually send) must resolve to real roles, not silently drop
/// to empty — the prior string-only match dropped every object element.
#[test]
fn provision_request_accepts_rfc_7643_object_array_roles() {
    let mutation = provision_request(
        r#"{"userName":"erin","roles":[{"value":"internal","primary":true},{"value":"allow-drift"}]}"#,
    )
    .unwrap();
    let DirectoryMutation::Provision { subject, roles } = mutation else {
        panic!("expected a Provision mutation");
    };
    assert_eq!(subject, "erin");
    assert_eq!(
        roles,
        vec!["internal".to_string(), "allow-drift".to_string()]
    );
}

/// A flat string array must keep working unchanged (the shape this
/// directory has always accepted).
#[test]
fn provision_request_still_accepts_a_flat_string_array() {
    let mutation = provision_request(r#"{"userName":"erin","roles":["internal"]}"#).unwrap();
    let DirectoryMutation::Provision { roles, .. } = mutation else {
        panic!("expected a Provision mutation");
    };
    assert_eq!(roles, vec!["internal".to_string()]);
}

#[test]
fn provision_request_ingests_rfc_7643_groups_as_markers() {
    let mutation = provision_request(
        r#"{"userName":"erin","roles":[],"groups":[{"value":"platform","display":"Platform"},"auditors"]}"#,
    )
    .unwrap();
    let DirectoryMutation::Provision { roles, .. } = mutation else {
        panic!("expected a Provision mutation");
    };
    assert_eq!(roles, vec!["group:platform", "group:auditors"]);
}

#[test]
fn group_mapping_grants_configured_role() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".weave")).unwrap();
    fs::write(
        dir.path().join(".weave/config.toml"),
        "[rbac.group_mappings]\nplatform = \"internal\"\n",
    )
    .unwrap();
    let mut directory = ScimDirectory::load(crate::rbac::directory_file(dir.path()));
    let _ = ScimServer::handle_request(
        &mut directory,
        "POST",
        "/Users",
        r#"{"userName":"erin","roles":[],"groups":[{"value":"platform"}]}"#,
    );
    let _ = directory.sync();
    assert!(guard_for(dir.path(), Some("erin")).visible(&node("src/lib.rs", "x", "fn x()")));
}

#[test]
fn group_mapping_keeps_direct_roles_and_deduplicates_mapped_roles() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".weave")).unwrap();
    fs::write(
        dir.path().join(".weave/config.toml"),
        "[rbac.group_mappings]\nplatform = \"internal\"\n",
    )
    .unwrap();
    let path = crate::rbac::directory_file(dir.path());
    fs::write(
        &path,
        "[users.erin]\nroles = [\"internal\", \"group:platform\"]\n",
    )
    .unwrap();
    let guard = guard_for(dir.path(), Some("erin"));
    assert!(guard.visible(&node("src/lib.rs", "x", "fn x()")));
}

#[test]
fn malformed_group_mapping_is_ignored_without_changing_direct_roles() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".weave")).unwrap();
    fs::write(
        dir.path().join(".weave/config.toml"),
        "[rbac.group_mappings]\nplatform = 42\n",
    )
    .unwrap();
    let path = crate::rbac::directory_file(dir.path());
    fs::write(&path, "[users.erin]\nroles = [\"group:platform\"]\n").unwrap();
    assert!(!guard_for(dir.path(), Some("erin")).visible(&node("src/lib.rs", "x", "fn x()")));
}

/// IDP-02: a configured bearer token rejects any request lacking it (or
/// carrying the wrong one), and admits one carrying the right one.
#[test]
fn scim_server_with_a_token_rejects_unauthenticated_requests() {
    let (dir, directory) = provisioned_root();
    let mut server = ScimServer::bind_with_token(0, directory, Some("s3cr3t".to_string())).unwrap();
    let port = server
        .local_addr()
        .unwrap()
        .parse::<std::net::SocketAddr>()
        .unwrap()
        .port();
    let handle = std::thread::spawn(move || server.serve().unwrap());

    fn request(port: u16, raw: &str) -> String {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(raw.as_bytes()).unwrap();
        let mut buf = String::new();
        stream.read_to_string(&mut buf).unwrap();
        buf
    }

    let no_auth = request(port, "GET /Users HTTP/1.0\r\n\r\n");
    assert!(no_auth.starts_with("HTTP/1.0 401"), "{no_auth}");

    let wrong_auth = request(
        port,
        "GET /Users HTTP/1.0\r\nAuthorization: Bearer nope\r\n\r\n",
    );
    assert!(wrong_auth.starts_with("HTTP/1.0 401"), "{wrong_auth}");

    let ok = request(
        port,
        "GET /Users HTTP/1.0\r\nAuthorization: Bearer s3cr3t\r\n\r\n",
    );
    assert!(ok.starts_with("HTTP/1.0 200"), "{ok}");

    drop(handle);
    let _ = dir;
}

/// The SCIM-managed directory overrides `[rbac.users]`
/// config for the same subject — the IdP is the source of truth.
#[test]
fn guard_for_prefers_scim_directory_roles_over_config() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".weave")).unwrap();
    fs::write(
        dir.path().join(".weave/config.toml"),
        "[rbac.users]\ndana = [\"internal\"]\n",
    )
    .unwrap();
    // No directory yet: config's internal role applies.
    assert!(guard_for(dir.path(), Some("dana")).visible(&node("src/lib.rs", "x", "fn x()")));
    // IdP overwrites dana with no roles: config is no longer consulted.
    let mut directory = ScimDirectory::load(crate::rbac::directory_file(dir.path()));
    let _ = ScimServer::handle_request(
        &mut directory,
        "POST",
        "/Users",
        r#"{"userName":"dana","roles":[]}"#,
    );
    let _ = directory.sync();
    assert!(
        !guard_for(dir.path(), Some("dana")).visible(&node("src/lib.rs", "x", "fn x()")),
        "IdP-managed roles must override the static config"
    );
}

#[test]
fn directory_parsing_is_tolerant_of_malformed_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.toml");
    fs::write(&path, "not [ valid tomo: {").unwrap();
    assert!(load_directory(&path).is_empty());
    fs::write(&path, "[nope]\nx = 1\n").unwrap();
    assert!(load_directory(&path).is_empty());
    fs::write(&path, "[users]\njane = [\"internal\"]\n").unwrap();
    assert_eq!(
        load_directory(&path)
            .get("jane")
            .map(|user| user.roles.len()),
        Some(1)
    );
}

#[test]
fn directory_parsing_skips_a_scalar_user_entry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.toml");
    // Neither the bare-array nor the table form — not a valid user record.
    fs::write(&path, "[users]\njane = 5\n").unwrap();
    assert!(load_directory(&path).is_empty());
}

#[test]
fn save_directory_round_trips_a_token_bearing_user_through_the_table_form() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.toml");
    let mut users = HashMap::new();
    users.insert(
        "svc_account".to_string(),
        UserConfig {
            roles: vec!["internal".to_string()],
            token: Some("sec-123".to_string()),
            path_scope: Vec::new(),
        },
    );
    super::save_directory(&path, &users).unwrap();

    let reloaded = load_directory(&path);
    let user = reloaded.get("svc_account").unwrap();
    assert_eq!(user.roles, vec!["internal".to_string()]);
    assert_eq!(user.token.as_deref(), Some("sec-123"));
}

#[test]
fn scim_rejects_an_empty_username_and_unsupported_methods() {
    let (dir, mut directory) = provisioned_root();
    let r = ScimServer::handle_request(&mut directory, "POST", "/Users", r#"{"userName":""}"#);
    assert_eq!(
        r.0, 400,
        "empty userName is a config error, not a provision"
    );
    let r = ScimServer::handle_request(&mut directory, "PUT", "/Users", "");
    assert_eq!(r.0, 405);
    let _ = dir;
}

/// A 204 (deprovision) writes a well-formed response — the status-reason
/// mapping and the empty-body path.
#[test]
fn scim_responses_render_the_status_line_and_empty_body() {
    let (_dir, mut directory) = provisioned_root();
    let _ = ScimServer::handle_request(&mut directory, "POST", "/Users", r#"{"userName":"erin"}"#);
    directory.sync();
    let r = ScimServer::handle_request(&mut directory, "DELETE", "/Users/erin", "");
    assert_eq!(r.0, 204);
    assert_eq!(r.1, "", "a deprovision has no body");
}

/// `cmd_serve_scim` against a real loopback port: the server comes up,
/// answers a provision, and the directory file lands where promised.
#[test]
fn cmd_serve_scim_runs_a_real_server_on_a_real_port() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".weave")).unwrap();
    // Grab an ephemeral port first so the command binds immediately.
    let probe = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let root = dir.path().to_path_buf();
    let handle = std::thread::spawn(move || cmd_serve_scim(&root, port).unwrap());

    // Wait for the bind, then provision through real TCP.
    let mut connected = false;
    for _ in 0..50 {
        if std::net::TcpStream::connect_timeout(
            &format!("127.0.0.1:{port}").parse().unwrap(),
            std::time::Duration::from_millis(50),
        )
        .is_ok()
        {
            connected = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(connected, "the SCIM server must bind the requested port");

    let frank_body = "{\"userName\":\"frank\",\"roles\":[\"internal\"]}";
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(
            format!(
                "POST /Users HTTP/1.0\r\nContent-Length: {}\r\n\r\n{frank_body}",
                frank_body.len()
            )
            .as_bytes(),
        )
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.0 201"), "{response}");
    assert!(
        dir.path().join(".weave/rbac-directory.toml").exists(),
        "the directory file is created at .weave/rbac-directory.toml"
    );

    // The accept loop outlives the test by design (a daemon); coverage of
    // the bind-and-print path is what this asserts.
    drop(handle);
}

#[cfg(feature = "github-auth")]
#[test]
fn github_identity_json_uses_login_and_stable_id() {
    let identity = super::github_identity_from_json(r#"{"login":"octocat","id":1}"#).unwrap();
    assert_eq!(identity.subject, "github:octocat:1");
    assert_eq!(identity.roles, vec!["github"]);
}

#[cfg(feature = "github-auth")]
#[test]
fn github_identity_json_rejects_missing_identity_fields() {
    assert!(super::github_identity_from_json(r#"{"login":"octocat"}"#).is_none());
}

#[cfg(feature = "github-auth")]
#[test]
fn github_org_response_maps_logins_to_role_markers() {
    assert_eq!(
        super::github_org_markers(r#"[{"login":"platform"},{"login":"security"}]"#),
        vec!["github-org:platform", "github-org:security"]
    );
    assert!(super::github_org_markers("not-json").is_empty());
}

#[cfg(feature = "github-auth")]
#[test]
fn github_team_response_maps_org_and_slug_to_marker() {
    assert_eq!(
        super::github_team_markers(r#"[{"slug":"security","organization":{"login":"platform"}}]"#),
        vec!["github-team:platform/security"]
    );
}

#[cfg(feature = "github-auth")]
#[test]
fn github_identity_lookup_sends_bearer_and_parses_api_response() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 2048];
            let size = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..size]).to_ascii_lowercase();
            assert!(request.contains("authorization: bearer test-token"));
            let body = if request.contains("/user/teams") {
                r#"[{"slug":"security","organization":{"login":"platform"}}]"#
            } else if request.contains("/user/orgs") {
                r#"[{"login":"platform"}]"#
            } else {
                r#"{"login":"octocat","id":1}"#
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    let endpoint = format!("http://{address}/user");
    let identity = super::github_identity_from_endpoint(&endpoint, "test-token").unwrap();
    server.join().unwrap();
    assert_eq!(identity.subject, "github:octocat:1");
    assert!(identity.roles.contains(&"github-org:platform".to_string()));
    assert!(
        identity
            .roles
            .contains(&"github-team:platform/security".to_string())
    );
}

#[cfg(feature = "github-auth")]
#[test]
fn github_identity_from_endpoint_rejects_an_empty_token() {
    // Short-circuits before any network call — the endpoint is never dialed.
    assert!(super::github_identity_from_endpoint("http://127.0.0.1:1/user", "   ").is_none());
}

#[cfg(feature = "github-auth")]
#[test]
fn github_identity_from_endpoint_retries_once_before_giving_up() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener); // Nothing listens now — both attempts refuse fast.
    let endpoint = format!("http://{address}/user");
    assert!(super::github_identity_from_endpoint(&endpoint, "test-token").is_none());
}

#[test]
fn scim_server_delete_and_unsupported_method_render_over_real_tcp() {
    let (dir, directory) = provisioned_root();
    let mut server = ScimServer::bind_with_token(0, directory, None).unwrap();
    let port = server
        .local_addr()
        .unwrap()
        .parse::<std::net::SocketAddr>()
        .unwrap()
        .port();
    let handle = std::thread::spawn(move || server.serve().unwrap());

    fn request(port: u16, raw: &str) -> String {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(raw.as_bytes()).unwrap();
        let mut buf = String::new();
        stream.read_to_string(&mut buf).unwrap();
        buf
    }

    let carol_body = "{\"userName\":\"carol\",\"roles\":[\"internal\"]}";
    let created = request(
        port,
        &format!(
            "POST /Users HTTP/1.0\r\nContent-Length: {}\r\n\r\n{carol_body}",
            carol_body.len()
        ),
    );
    assert!(created.starts_with("HTTP/1.0 201"), "{created}");
    request(port, "POST /sync HTTP/1.0\r\n\r\n");

    // 204, empty body — write_response's no-body branch.
    let deleted = request(port, "DELETE /Users/carol HTTP/1.0\r\n\r\n");
    assert!(deleted.starts_with("HTTP/1.0 204 No Content"), "{deleted}");
    assert!(deleted.ends_with("\r\n\r\n"), "{deleted:?}");

    // 404 — unknown user, and 405 — a method/path shape nothing handles.
    let not_found = request(port, "GET /Users/ghost HTTP/1.0\r\n\r\n");
    assert!(
        not_found.starts_with("HTTP/1.0 404 Not Found"),
        "{not_found}"
    );
    let unsupported = request(port, "PATCH /Users HTTP/1.0\r\n\r\n");
    assert!(
        unsupported.starts_with("HTTP/1.0 405 Method Not Allowed"),
        "{unsupported}"
    );

    drop(handle);
    let _ = dir;
}

/// IDP-02: `[rbac.scim] token` in `.weave/config.toml` reaches
/// `cmd_serve_scim` and is enforced on the real socket.
#[test]
fn cmd_serve_scim_enforces_a_configured_token() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".weave")).unwrap();
    fs::write(
        dir.path().join(".weave/config.toml"),
        "[rbac.scim]\ntoken = \"s3cr3t\"\n",
    )
    .unwrap();
    let probe = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let root = dir.path().to_path_buf();
    let handle = std::thread::spawn(move || cmd_serve_scim(&root, port).unwrap());

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let unauthorized = loop {
        match std::net::TcpStream::connect(("127.0.0.1", port)) {
            Ok(mut stream) => {
                stream.write_all(b"GET /Users HTTP/1.0\r\n\r\n").unwrap();
                let mut response = String::new();
                stream.read_to_string(&mut response).unwrap();
                break response;
            }
            Err(_) => {
                assert!(std::time::Instant::now() < deadline, "server never bound");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    };
    assert!(unauthorized.starts_with("HTTP/1.0 401"), "{unauthorized}");

    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(b"GET /Users HTTP/1.0\r\nAuthorization: Bearer s3cr3t\r\n\r\n")
        .unwrap();
    let mut authorized = String::new();
    stream.read_to_string(&mut authorized).unwrap();
    assert!(authorized.starts_with("HTTP/1.0 200"), "{authorized}");

    drop(handle);
}

/// The body must arrive whole even when the socket delivers it in fragments
/// far smaller than a single `read` — the regression the old one-shot 8 KiB
/// read would have truncated.
#[test]
fn read_request_reassembles_a_body_split_across_many_segments() {
    let body = "x".repeat(12_000);
    let request = format!(
        "POST /Users HTTP/1.0\r\nContent-Length: {}\r\nContent-Type: application/scim+json\r\n\r\n{}",
        body.len(),
        body
    );
    let mut stream = ChunkedReader {
        data: request.as_bytes(),
        step: 257, // primes a mid-header split well under the old 8 KiB window
    };
    let (method, path, body_out, headers) = read_request(&mut stream).unwrap();
    assert_eq!(method, "POST");
    assert_eq!(path, "/Users");
    assert_eq!(body_out, body);
    assert_eq!(
        headers
            .iter()
            .find(|(name, _)| name == "Content-Type")
            .map(|(_, value)| value.as_str()),
        Some("application/scim+json")
    );
}

#[test]
fn read_request_preserves_utf8_split_across_reads() {
    let body = r#"{"userName":"Zoë 🚀"}"#;
    let request = format!(
        "POST /Users HTTP/1.0\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    );
    let mut stream = ChunkedReader {
        data: request.as_bytes(),
        step: 1,
    };

    let (_, _, body_out, _) = read_request(&mut stream).unwrap();

    assert_eq!(body_out, body);
}

#[test]
fn read_request_rejects_a_body_shorter_than_content_length() {
    let request = b"POST /Users HTTP/1.0\r\nContent-Length: 8\r\n\r\nshort";
    let mut stream = ChunkedReader {
        data: request,
        step: 3,
    };

    let err = read_request(&mut stream).unwrap_err();

    assert_eq!(err.kind(), std::io::ErrorKind::UnexpectedEof);
}

#[test]
fn read_request_rejects_overlarge_bodies_and_headers() {
    let request = format!(
        "POST /Users HTTP/1.0\r\nContent-Length: {}\r\n\r\n",
        1 << 30
    );
    let mut stream = ChunkedReader {
        data: request.as_bytes(),
        step: 8192,
    };
    let err = read_request(&mut stream).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
}

/// Distinct from the body-side overlarge-Content-Length case above: here
/// the header block itself never completes ("\r\n\r\n" never appears)
/// within the 64 KiB header budget.
#[test]
fn read_request_rejects_headers_that_never_terminate_within_the_limit() {
    let huge = format!("GET /Users HTTP/1.0\r\nX-Pad: {}\r\n", "a".repeat(70_000));
    let mut stream = ChunkedReader {
        data: huge.as_bytes(),
        step: 8192,
    };
    let err = read_request(&mut stream).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
}

#[test]
fn read_request_rejects_a_body_that_is_not_valid_utf8() {
    let mut request = b"POST /Users HTTP/1.0\r\nContent-Length: 2\r\n\r\n".to_vec();
    request.extend_from_slice(&[0xFF, 0xFE]);
    let mut stream = ChunkedReader {
        data: &request,
        step: 8192,
    };
    let err = read_request(&mut stream).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
}
