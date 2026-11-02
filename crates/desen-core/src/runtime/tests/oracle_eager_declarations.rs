use super::*;

#[test]
fn eager_oracle_materializes_real_pure_declaration_nodes_without_reading_values() {
    let source = "thing app\n  state.local: { $base = 7, $created: text = uid() }\n  state.derived: { $one = $base + 1, $two = $base * 2 }\n";
    let package = package("app", &[("screens/app.dsn", source)]);
    let mut normal = Harness::launch(&package);
    let mut eager = Harness::launch(&package);
    assert!(normal.diagnostics().is_empty() && eager.diagnostics().is_empty());
    let before = eager.rt.oracle_observation();
    let nodes = normal.rt.g.len();
    eager.rt.oracle_materialize_declarations();
    assert_eq!(
        eager.rt.g.len(),
        nodes + 2,
        "the actual eager control must allocate both cold lexical derived cache nodes"
    );
    assert_eq!(normal.rt.g.len(), nodes, "normal mode stays lazy");
    assert_eq!(
        eager.rt.oracle_observation(),
        before,
        "allocation alone cannot consume uid/time/task/watch/history state"
    );
    assert_eq!(normal.rt.oracle_observation(), before);
    eager.rt.oracle_materialize_declarations();
    assert_eq!(eager.rt.g.len(), nodes + 2, "same existing cache identity is reused");
    let a = normal.find("screens/app.dsn#app");
    let b = eager.find("screens/app.dsn#app");
    assert_eq!(normal.state(a, "one"), eager.state(b, "one"));
    assert_eq!(normal.rt.g.len(), nodes + 1);
    assert_eq!(eager.rt.g.len(), nodes + 2);
    assert_eq!(normal.rt.oracle_observation(), eager.rt.oracle_observation());
}
