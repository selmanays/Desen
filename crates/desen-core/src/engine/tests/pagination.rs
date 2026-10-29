//! Existing Engine protocol only. Original Git BASE stops at source
//! admission; the declared A4 prefix reaches the pagination assertions.
use super::*;
use crate::base::archive::{Archive, Entry};
use desen_frame::{HttpRequest, Response, ResponsePart};

const MANIFEST: &str = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
const CONTRACT: &str = "data items(folder: text): list<number>\n  paginated: true\n";
const BINDINGS: &[u8] = br#"{"desen":1,"package":"test/app","api":"https://api.example.test","data":{"items":{"get":"/items","page":{"kind":"cursor","param":"cursor","items":"/items","next":"/next"}}}}"#;
const APP: &str = r#"page app

thing app
  geometry.size.width: 200
  geometry.size.height: $height
  interaction.keyboard.key("s"): set $shown = true
  interaction.keyboard.key("r"): increment $height
  layout.flow: vertical
  scroll.scrollable: true
  state.local: { $shown = true, $height = 200 }
  data.binding: { $feed = items(folder: "inbox") }
  structure.screen: true

  thing list
    existence.visible: $shown
    geometry.size.width: 200
    geometry.size.height: count($feed.value) * 80
    data.pagination.source: $feed
    data.pagination.threshold: 0
"#;

fn http(out: &TickOutput) -> Vec<&HttpRequest> {
    out.requests
        .iter()
        .filter_map(|request| match request {
            Request::Http(request) => Some(request),
            _ => None,
        })
        .collect()
}
fn loaded(source: &str, extra: &[(&str, &str)]) -> (Engine, TickOutput) {
    let files = [("package.dsn", MANIFEST), ("pages/app.dsn", source), ("contract.dsn", CONTRACT)];
    let archive = Archive::from_entries(
        files
            .iter()
            .chain(extra)
            .map(|(path, text)| Entry { path: (*path).to_string(), bytes: text.as_bytes().to_vec() })
            .collect(),
    )
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load { archive, hash: None, bindings: Some(BINDINGS.to_vec()) }),
    }) else {
        panic!("load result")
    };
    assert!(result.ok, "source capability admission, not pagination behavior: {:?}", result.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    (engine, out)
}
fn answer(engine: &mut Engine, time: f64, id: u64, body: &[u8]) -> TickOutput {
    for (at, part) in [
        ResponsePart::Head { status: 200, headers: Vec::new() },
        ResponsePart::Chunk { bytes: body.to_vec() },
        ResponsePart::End,
    ]
    .into_iter()
    .enumerate()
    {
        engine.send(Message {
            t: time + at as f64 / 10.0,
            body: MessageBody::Response(Response { request: id, part }),
        });
    }
    let out = tick(engine, time + 1.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out
}
fn field(engine: &mut Engine, name: &str) -> Value {
    let Some(Value::Source(capability)) = engine.state("screens/app.dsn#app", "feed") else {
        panic!("source capability")
    };
    let fields = engine.source_fields(&capability).unwrap();
    let Value::Record(source) = fields else { panic!("source fields") };
    source.get(name).cloned().unwrap_or(Value::None)
}

#[test]
fn pagination_after_real_layout_fills_the_scroller_then_stops() {
    let (mut engine, out) = loaded(APP, &[]);
    assert_eq!(http(&out).len(), 1);
    let id = http(&out)[0].id;
    let out = answer(&mut engine, 4.0, id, br#"{"items":[1],"next":"two"}"#);
    assert_eq!(http(&out).len(), 1, "the first page leaves visible space in the authored 200px scroller");
    assert!(http(&out)[0].url.ends_with("folder=inbox&cursor=two"));
    assert_eq!(field(&mut engine, "paging"), Value::Boolean(true));
    let next = http(&out)[0].id;
    let out = answer(&mut engine, 6.0, next, br#"{"items":[2,3],"next":"three"}"#);
    assert!(http(&out).is_empty(), "the list is now 240px; the actual scroller is 200px");
    assert_eq!(
        field(&mut engine, "value"),
        Value::list(vec![Value::Number(1.0), Value::Number(2.0), Value::Number(3.0)])
    );
    assert_eq!(field(&mut engine, "paging"), Value::Boolean(false));
}

#[test]
fn pagination_respects_effective_visibility_and_percentage_threshold() {
    let source = APP
        .replace("$shown = true,", "$shown = false,")
        .replace("data.pagination.threshold: 0", "data.pagination.threshold: 25%");
    let (mut engine, out) = loaded(&source, &[]);
    let id = http(&out)[0].id;
    let out = answer(&mut engine, 4.0, id, br#"{"items":[1,2,3],"next":"two"}"#);
    assert!(http(&out).is_empty(), "a hidden pagination trigger does not request a page");
    engine.send(key(6.0, 10, "s", false));
    let out = tick(&mut engine, 7.0);
    assert_eq!(http(&out).len(), 1, "40px remaining is within 25% of the real 200px window");
}

#[test]
fn failed_page_waits_for_the_actual_scroller_measurement_to_change() {
    let (mut engine, out) = loaded(APP, &[]);
    let first = http(&out)[0].id;
    let out = answer(&mut engine, 4.0, first, br#"{"items":[1],"next":"two"}"#);
    let page = http(&out)[0].id;
    engine.send(Message {
        t: 6.0,
        body: MessageBody::Response(Response {
            request: page,
            part: ResponsePart::Error { reason: desen_frame::NetworkFailure::Network },
        }),
    });
    assert!(http(&tick(&mut engine, 7.0)).is_empty());
    assert!(http(&tick(&mut engine, 8.0)).is_empty(), "the same geometry cannot retry the failed page");
    engine.send(key(9.0, 11, "r", false));
    let out = tick(&mut engine, 10.0);
    assert_eq!(http(&out).len(), 1, "a real one-pixel scroller resize permits one retry");
    assert!(http(&out)[0].url.ends_with("cursor=two"));
    assert_ne!(http(&out)[0].id, page);
}

#[test]
fn source_parameter_pagination_keeps_equal_valued_sources_distinct() {
    let source = APP.replace("$feed = items(folder: \"inbox\")", "$feed = items(folder: \"first\"), $other = items(folder: \"second\")")
        .replace("    geometry.size.width: 200\n    geometry.size.height: count($feed.value) * 80\n    data.pagination.source: $feed\n    data.pagination.threshold: 0", "    chosen: $other\n    structure.instance: feed-list");
    let template = "thing feed-list\n  geometry.size.width: 200\n  geometry.size.height: count($chosen.value) * 80\n  data.pagination.source: $chosen\n  data.pagination.threshold: 0\n  structure.template: true\n  structure.parameters: { $chosen: source<list<number>> }\n";
    let (mut engine, out) = loaded(&source, &[("templates/feed-list.dsn", template)]);
    assert_eq!(http(&out).len(), 2);
    let first = http(&out)[0].id;
    let second = http(&out)[1].id;
    let out = answer(&mut engine, 4.0, first, br#"{"items":[1],"next":"next"}"#);
    assert!(http(&out).is_empty());
    let out = answer(&mut engine, 6.0, second, br#"{"items":[1],"next":"next"}"#);
    assert_eq!(http(&out).len(), 1);
    assert!(
        http(&out)[0].url.contains("folder=second&cursor=next"),
        "the template argument names the second source, not an equal record"
    );
}
