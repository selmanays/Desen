use super::*;

fn readiness_fixture(mode: &str) -> (Fixture, String, PathBuf) {
    let fixture = Fixture::new("success");
    let connection = fixture.connected();
    until(|| (fixture.adapter.0.processes.load(Ordering::Acquire) == 0).then_some(()));
    fs::write(&fixture.adapter.0.config.executable, READINESS_SCRIPT.replace("@MODE@", mode)).unwrap();
    let config = fixture.adapter.0.config.root.join("profiles").join(&connection).join("config");
    (fixture, connection, config)
}

fn initialize(
    fixture: &Fixture,
    connection: &str,
    stop: Stop,
) -> Result<(protocol::Conversation, Vec<crate::ai::http::Model>), Failure> {
    protocol::Conversation::initialize(
        &fixture.adapter.0,
        &fixture.adapter.0.config.root.join("profiles").join(connection),
        stop,
        Some("fixture-discovered-model"),
    )
}

fn initialization_stop(fixture: &Fixture, connection: &str) -> Stop {
    let record = fixture.adapter.0.state.lock().unwrap().connections[connection].clone();
    connection_stop(&fixture.adapter.0, &record)
}

#[test]
fn generation_initialization_waits_for_connected_advertised_mcp_tool_before_returning() {
    let (fixture, connection, config) = readiness_fixture("pending-then-connected");
    let result = initialize(&fixture, &connection, initialization_stop(&fixture, &connection));
    assert!(result.is_ok(), "A pending server may become ready within the same operation");
    assert!(config.join("tools-list-served").exists(), "Initialize must serve the actual tool schema");
    let polls = fs::read_to_string(config.join("status-count")).unwrap_or_default();
    assert_eq!(polls.trim(), "2", "Pending SDK initialization is not tool readiness");
    assert!(!config.join("unexpected-user").exists());
    drop(result);
    assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
}

#[test]
fn generation_initialization_rejects_failed_or_foreign_advertised_tools() {
    for mode in ["failed", "needs-auth", "foreign-tool"] {
        let (fixture, connection, config) = readiness_fixture(mode);
        let result = initialize(&fixture, &connection, initialization_stop(&fixture, &connection));
        assert!(result.is_err(), "A {mode} server must not admit a generation");
        let expected =
            if mode == "needs-auth" { FailureKind::Reauthentication } else { FailureKind::Unavailable };
        assert_eq!(result.err().unwrap().kind, expected, "{mode}");
        assert!(!config.join("unexpected-user").exists());
        assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
    }
}

#[test]
fn generation_initialization_missing_or_unserved_tool_keeps_the_original_deadline() {
    for mode in ["missing-server", "unserved-tool"] {
        let (fixture, connection, config) = readiness_fixture(mode);
        let mut stop = initialization_stop(&fixture, &connection);
        stop.deadline = Instant::now() + Duration::from_millis(180);
        let started = Instant::now();
        let result = initialize(&fixture, &connection, stop);
        assert!(result.is_err(), "A {mode} advertisement cannot authorize a prompt");
        assert_eq!(result.err().unwrap().kind, FailureKind::Timeout, "{mode}");
        assert!(started.elapsed() < Duration::from_secs(2), "Polling must not renew its deadline");
        assert!(!config.join("unexpected-user").exists());
        assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
    }
}

#[test]
fn generation_initialization_pending_tool_observes_cancellation_and_reaps_process() {
    let (fixture, connection, config) = readiness_fixture("missing-server");
    let cancelled = Arc::new(AtomicBool::new(false));
    let mut stop = initialization_stop(&fixture, &connection);
    stop.flags.push(cancelled.clone());
    let marker = config.join("status-count");
    let cancellation = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_millis(300);
        while !marker.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        cancelled.store(true, Ordering::Release);
    });
    let result = initialize(&fixture, &connection, stop);
    cancellation.join().unwrap();
    assert!(result.is_err(), "Pending MCP discovery must observe auth revocation before returning");
    assert_eq!(result.err().unwrap().kind, FailureKind::Reauthentication);
    assert!(!config.join("unexpected-user").exists());
    assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
}

// No model is invoked. This executable speaks only the public control/MCP
// startup protocol, including status queries interleaved with MCP requests.
const READINESS_SCRIPT: &str = r##"#!/bin/sh
mode='@MODE@'
status_count=0
ready=false
reply_status() {
  status_count=$((status_count + 1))
  printf '%s\n' "$status_count" > "$CLAUDE_CONFIG_DIR/status-count"
  id=$(printf '%s' "$line" | /usr/bin/sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
  servers='[]'
  if [ "$mode" = unserved-tool ]; then
    servers='[{"name":"desen","status":"connected","tools":[{"name":"desen_authoring"}]}]'
  elif [ "$ready" = true ] && [ "$mode" != missing-server ]; then
    status=connected
    tool=desen_authoring
    if [ "$mode" = failed ]; then status=failed; fi
    if [ "$mode" = needs-auth ]; then status=needs-auth; fi
    if [ "$mode" = foreign-tool ]; then tool=foreign_tool; fi
    if [ "$mode" = pending-then-connected ] && [ "$status_count" = 1 ]; then status=pending; fi
    servers="[{\"name\":\"desen\",\"status\":\"$status\",\"tools\":[{\"name\":\"$tool\"}]}]"
  fi
  printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":{"mcpServers":%s}}}\n' "$id" "$servers"
}
read_reply() {
  while IFS= read -r line; do
    case "$line" in
      *'"subtype":"mcp_status"'*) reply_status ;;
      *'"type":"user"'*) : > "$CLAUDE_CONFIG_DIR/unexpected-user"; exit 3 ;;
      *) return 0 ;;
    esac
  done
  exit 0
}
IFS= read -r initialize || exit 1
id=$(printf '%s' "$initialize" | /usr/bin/sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":{"account":{"apiProvider":"firstParty"},"models":[{"value":"fixture-discovered-model","displayName":"Fixture model"}]}}}\n' "$id"
IFS= read -r first_status || exit 0
case "$first_status" in *'"subtype":"mcp_status"'*) ;; *) exit 6 ;; esac
if [ "$mode" != unserved-tool ]; then
  printf '%s\n' '{"type":"control_request","request_id":"ready-init","request":{"subtype":"mcp_message","server_name":"desen","message":{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"fixture","version":"1"},"capabilities":{}}}}}'
  read_reply
  printf '%s\n' '{"type":"control_request","request_id":"ready-notification","request":{"subtype":"mcp_message","server_name":"desen","message":{"jsonrpc":"2.0","method":"notifications/initialized"}}}'
  read_reply
  printf '%s\n' '{"type":"control_request","request_id":"ready-list","request":{"subtype":"mcp_message","server_name":"desen","message":{"jsonrpc":"2.0","id":2,"method":"tools/list"}}}'
  read_reply
  printf '%s\n' "$line" > "$CLAUDE_CONFIG_DIR/served-schema"
  case "$line" in *'"name":"desen_authoring"'*) : > "$CLAUDE_CONFIG_DIR/tools-list-served" ;; *) exit 4 ;; esac
  ready=true
fi
line=$first_status
reply_status
while IFS= read -r line; do
  case "$line" in
    *'"subtype":"mcp_status"'*) reply_status ;;
    *'"type":"user"'*) : > "$CLAUDE_CONFIG_DIR/unexpected-user"; exit 3 ;;
    *) exit 5 ;;
  esac
done
"##;
