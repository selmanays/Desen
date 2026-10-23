use super::*;

fn quota_fixture(mode: &str) -> (Fixture, String, PathBuf) {
    quota_fixture_with_limits(mode, limits())
}

fn quota_fixture_with_limits(mode: &str, limits: ProcessLimits) -> (Fixture, String, PathBuf) {
    let fixture = Fixture::with_limits("success", limits);
    let connection = fixture.connected();
    until(|| (fixture.adapter.0.processes.load(Ordering::Acquire) == 0).then_some(()));
    fs::write(&fixture.adapter.0.config.executable, QUOTA_SCRIPT.replace("@MODE@", mode)).unwrap();
    let config = fixture.adapter.0.config.root.join("profiles").join(&connection).join("config");
    (fixture, connection, config)
}

#[test]
fn current_quota_queries_the_owned_cli_without_starting_a_model_and_preserves_real_windows() {
    for (mode, reset) in
        [("success", 1_893_456_000_000), ("offset", 1_893_456_000_000), ("fraction", 1_893_456_000_123)]
    {
        let (fixture, connection, config) = quota_fixture(mode);
        let rows = fixture.adapter.quotas(&context("quota-device")).unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert!(row.failure.is_none(), "The actual metadata reply is not a generation");
        assert_eq!(row.provider, Provider::Claude);
        assert_eq!(row.connection.as_deref(), Some(connection.as_str()));
        assert_eq!(row.label, "fixture@example.invalid");
        assert_eq!(row.source, Some("claude-code-get-usage"));
        assert!(row.observed_at_ms.is_some());
        assert_eq!(row.windows.len(), 4);
        assert_eq!(row.windows[0].window, "five-hour");
        assert_eq!(row.windows[0].duration_minutes, Some(300));
        assert_eq!(row.windows[0].utilization, Some(0.375));
        assert_eq!(row.windows[0].resets_at_ms, Some(reset));
        assert_eq!(row.windows[1].window, "seven-day");
        assert_eq!(row.windows[1].duration_minutes, Some(10_080));
        assert_eq!(row.windows[1].utilization, Some(0.0), "Only an actual zero becomes zero");
        assert_eq!(row.windows[2].window, "seven-day-opus");
        assert_eq!(row.windows[2].utilization, None, "Not reported is not zero");
        assert_eq!(row.windows[2].resets_at_ms, None);
        assert_eq!(row.windows[3].window, "seven-day-sonnet");
        assert_eq!(row.windows[3].utilization, Some(1.0));
        assert!(!format!("{row:?}").contains("sensitive-ignored"));
        let request = fs::read_to_string(config.join("quota-request")).unwrap();
        let request = json::parse(&request).unwrap();
        let request = request.get("request").unwrap();
        assert_eq!(request, &object(vec![("subtype", text("get_usage"))]));
        assert!(!config.join("unexpected-user").exists());
        assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
    }
}

#[test]
fn quota_control_failure_or_invalid_values_never_become_zero_or_an_old_snapshot() {
    for (mode, kind) in [
        ("unsupported", FailureKind::Unconfigured),
        ("private-error", FailureKind::Unavailable),
        ("not-reported", FailureKind::Unavailable),
        ("bad-percentage", FailureKind::Unavailable),
        ("bad-date", FailureKind::Unavailable),
        ("bad-offset", FailureKind::Unavailable),
        ("bad-leap-second", FailureKind::Unavailable),
        ("bad-envelope", FailureKind::Unavailable),
    ] {
        let (fixture, connection, config) = quota_fixture(mode);
        let rows = fixture.adapter.quotas(&context("quota-device")).unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.connection.as_deref(), Some(connection.as_str()));
        assert_eq!(row.failure.as_ref().unwrap().kind, kind, "{mode}");
        assert!(row.windows.is_empty(), "A failed refresh cannot claim current values");
        assert!(row.observed_at_ms.is_none());
        assert!(!format!("{row:?}").contains("sensitive-ignored"));
        assert!(!config.join("unexpected-user").exists());
        assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
    }
}

#[test]
fn quota_refresh_is_owner_session_and_deadline_bound_and_reaps_its_metadata_process() {
    let (fixture, _, config) = quota_fixture("blocked");
    let mut foreign = context("quota-device");
    foreign.account = "22222222222222222222222222222222".into();
    assert_eq!(fixture.adapter.quotas(&foreign).unwrap_err().kind, FailureKind::Permission);
    let mut expired = context("quota-device");
    expired.deadline = Instant::now();
    assert_eq!(fixture.adapter.quotas(&expired).unwrap_err().kind, FailureKind::Reauthentication);

    let auth = context("quota-device");
    let cancelled = auth.cancelled.clone();
    let marker = config.join("quota-request");
    let cancel = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !marker.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        cancelled.store(true, Ordering::Release);
    });
    let result = fixture.adapter.quotas(&auth);
    cancel.join().unwrap();
    assert_eq!(result.unwrap_err().kind, FailureKind::Reauthentication);
    assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
    assert!(!config.join("unexpected-user").exists());

    let mut bounds = limits();
    bounds.operation_timeout = Duration::from_millis(180);
    let (fixture, _, _) = quota_fixture_with_limits("blocked", bounds);
    let started = Instant::now();
    let rows = fixture.adapter.quotas(&context("quota-device")).unwrap();
    assert_eq!(rows[0].failure.as_ref().unwrap().kind, FailureKind::Timeout);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
}

#[test]
fn quota_rows_revoked_while_another_claude_connection_waits_are_omitted() {
    let fixture = Fixture::new("success");
    let mut connections = [fixture.connected(), fixture.connected()];
    connections.sort();
    until(|| (fixture.adapter.0.processes.load(Ordering::Acquire) == 0).then_some(()));
    fs::write(&fixture.adapter.0.config.executable, QUOTA_SCRIPT.replace("@MODE@", "success")).unwrap();
    let config = |id: &str| fixture.adapter.0.config.root.join("profiles").join(id).join("config");
    let first = config(&connections[0]);
    let second = config(&connections[1]);
    fs::write(second.join("quota-block"), []).unwrap();
    let adapter = fixture.adapter.clone();
    let query = thread::spawn(move || adapter.quotas(&context("quota-device")).unwrap());
    until(|| second.join("quota-request").exists().then_some(()));
    assert!(first.join("quota-request").exists(), "the earlier connection already returned its snapshot");
    fixture.adapter.disconnect(OWNER, &connections[0]).unwrap();
    fs::write(second.join("quota-release"), []).unwrap();
    let rows = query.join().unwrap();
    let Json::Array(rows) = crate::ai::quota::json(rows, 1 << 20).unwrap() else {
        panic!("quota JSON is an array")
    };
    assert!(
        !rows.iter().any(|row| row.get("connection") == Some(&text(&connections[0]))),
        "a completed disconnect must remove an earlier snapshot after all connection I/O"
    );
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("connection"), Some(&text(&connections[1])));
    assert_eq!(rows[0].get("status"), Some(&text("available")));
    assert!(!second.join("unexpected-user").exists());
    assert_eq!(fixture.adapter.0.processes.load(Ordering::Acquire), 0);
}

// This fixture answers public SDK control metadata only. A user message is
// explicitly rejected; no model or credential is involved in these tests.
const QUOTA_SCRIPT: &str = r##"#!/bin/sh
mode='@MODE@'
if [ "$1" = auth ]; then
  printf '%s\n' '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","apiKeySource":null,"email":"fixture@example.invalid"}'
  exit 0
fi
IFS= read -r line || exit 1
id=$(printf '%s' "$line" | /usr/bin/sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":{"account":{"apiProvider":"firstParty"},"models":[]}}}\n' "$id"
IFS= read -r line || exit 0
case "$line" in
  *'"type":"user"'*) : > "$CLAUDE_CONFIG_DIR/unexpected-user"; exit 3 ;;
  *'"subtype":"get_usage"'*) printf '%s\n' "$line" > "$CLAUDE_CONFIG_DIR/quota-request" ;;
  *) exit 4 ;;
esac
id=$(printf '%s' "$line" | /usr/bin/sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
while [ -f "$CLAUDE_CONFIG_DIR/quota-block" ] && [ ! -f "$CLAUDE_CONFIG_DIR/quota-release" ]; do
  /bin/sleep 0.01
done
if [ "$mode" = blocked ]; then /bin/sleep 20; exit 0; fi
if [ "$mode" = unsupported ]; then
  printf '{"type":"control_response","response":{"subtype":"error","request_id":"%s","error":"Unknown control request subtype: get_usage; sensitive-ignored-value"}}\n' "$id"
elif [ "$mode" = private-error ]; then
  printf '{"type":"control_response","response":{"subtype":"error","request_id":"%s","error":"sensitive-ignored-value"}}\n' "$id"
elif [ "$mode" = not-reported ]; then
  printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":{"rate_limits_available":false,"rate_limits":null}}}\n' "$id"
else
  reset='2030-01-01T00:00:00Z'
  utilization=37.5
  case "$mode" in
    offset) reset='2030-01-01T01:00:00+01:00' ;;
    fraction) reset='2030-01-01T00:00:00.123456Z' ;;
    bad-date) reset='2030-02-30T00:00:00Z' ;;
    bad-offset) reset='2030-01-01T00:00:00+24:00' ;;
    bad-leap-second) reset='2030-01-01T00:00:60Z' ;;
    bad-percentage) utilization=101 ;;
    bad-envelope) id='sensitive-ignored-foreign-id' ;;
  esac
  printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":{"rate_limits_available":true,"rate_limits":{"five_hour":{"utilization":%s,"resets_at":"%s"},"seven_day":{"utilization":0,"resets_at":null},"seven_day_opus":{"utilization":null,"resets_at":null},"seven_day_sonnet":{"utilization":100,"resets_at":null},"unknown-private-window":{"sensitive-ignored":"sensitive-ignored-value"}},"sensitive-ignored":"sensitive-ignored-value"}}}\n' "$id" "$utilization" "$reset"
fi
while IFS= read -r line; do
  case "$line" in *'"type":"user"'*) : > "$CLAUDE_CONFIG_DIR/unexpected-user"; exit 3 ;; esac
done
"##;
