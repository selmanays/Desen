//! Exact baseline is the consumer foundation on packet14, before sample
//! request producers. Original Git BASE has no sampled constructor API.
use super::*;
use desen_frame::Request;

fn sampled(
    source: &str,
    contract: &str,
    samples: &[(&str, &str)],
    options: SampleOptions,
    files: Vec<(String, Vec<u8>)>,
) -> Harness {
    let mut inputs = vec![("screens/s.dsn", source), ("contract.dsn", contract)];
    inputs.extend_from_slice(samples);
    let package = package("s", &inputs);
    assert!(
        crate::compile::Program::unimplemented(&package).is_empty(),
        "source/sample capability admission"
    );
    let mut rt = Runtime::for_samples(&package, options).unwrap();
    rt.set_package_files(files);
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1000.0));
    Harness { rt, host, launched, time: 1000.0 }
}
fn advance(h: &mut Harness, time: f64) -> TaskResult {
    h.time = time;
    h.rt.sample_tasks(&mut *h.host, time)
}
fn source_field(h: &mut Harness, s: ThingRef, name: &str, field: &str) -> Value {
    let Value::Source(source) = h.state(s, name) else { panic!("source capability") };
    let Value::Record(fields) = h.rt.source_fields(&mut *h.host, &source).expect("owning runtime source")
    else {
        panic!("source fields")
    };
    fields.get(field).expect("actual native source field").clone()
}
fn no_http(task: &TaskResult) -> bool {
    !task
        .effects
        .iter()
        .any(|effect| matches!(effect, Effect::Request(Request::Http(_) | Request::HttpCancel { .. })))
}

#[test]
fn samples_evaluate_arguments_clock_and_uid_for_each_request_after_launch() {
    let design =
        "thing s\n  data.binding: { $left = feed(label: \"left\"), $right = feed(label: \"right\") }\n";
    let contract = "type Item\n  id: text\n  label: text\n  at: time\n\ndata feed(label: text): Item\n";
    let samples = [(
        "samples/feed.dsn",
        "sample feed\n  value: { id: uid(), label: $arguments.label, at: now() }\n  delay: 10ms\n",
    )];
    let mut h = sampled(design, contract, &samples, SampleOptions::default(), Vec::new());
    let s = h.find("screens/s.dsn#s");
    assert_eq!(source_field(&mut h, s, "left", "status"), Value::symbol("loading"));
    assert!(no_http(&h.launched));
    assert_eq!(h.rt.sample_due(), Some(1010.0));
    assert!(advance(&mut h, 1009.0).effects.is_empty());
    assert_eq!(source_field(&mut h, s, "left", "value"), Value::None);
    let task = advance(&mut h, 1010.0);
    assert!(no_http(&task));
    let Value::Record(left) = source_field(&mut h, s, "left", "value") else { panic!("left sample") };
    let Value::Record(right) = source_field(&mut h, s, "right", "value") else { panic!("right sample") };
    assert_eq!(left.get("label"), Some(&Value::text("left")));
    assert_eq!(right.get("label"), Some(&Value::text("right")));
    assert_eq!(left.get("at"), Some(&Value::Time(1000.0)));
    assert_eq!(right.get("at"), Some(&Value::Time(1000.0)));
    assert_ne!(left.get("id"), right.get("id"), "each request uses the actual running uid stream");
    assert_eq!(h.rt.sample_due(), None);
    assert!(h.diagnostics().is_empty());
    // The normal app path still emits its binding requests and never
    // enables a sample backend merely because sample files exist.
    let package = package("s", &[("screens/s.dsn", design), ("contract.dsn", contract), samples[0]]);
    let mut normal = Runtime::new(&package).unwrap();
    normal.set_bindings(&package, Some(br#"{"desen":1,"package":"test/app","api":"https://api.example.test","data":{"feed":{"get":"/feed"}}}"#));
    let output = normal.launch(&mut NoHost, LaunchOptions::headless(7, 1000.0));
    assert_eq!(
        output.effects.iter().filter(|effect| matches!(effect, Effect::Request(Request::Http(_)))).count(),
        2
    );
    assert_eq!(normal.sample_due(), None);
}

#[test]
fn sampled_pages_recompute_each_requested_page_and_keep_its_delay() {
    let mut h = sampled(
        "thing s\n  geometry.size: 200\n  scroll.scrollable: true\n  data.binding: { $feed = feed(folder: \"inbox\") }\n",
        "data feed(folder: text): list<{ label: text, at: time }>\n  paginated: true\n",
        &[(
            "samples/feed.dsn",
            "sample feed\n  pages: [[{ label: \"first-{$arguments.folder}\", at: now() }], [{ label: \"next-{$arguments.folder}\", at: now() }]]\n  delay: 10ms\n",
        )],
        SampleOptions::default(),
        Vec::new(),
    );
    h.host = Box::new(BoxHost { x: 0.0, y: 0.0, width: 200.0, height: 200.0 });
    let s = h.find("screens/s.dsn#s");
    assert_eq!(source_field(&mut h, s, "feed", "status"), Value::symbol("loading"));
    advance(&mut h, 1010.0);
    assert_eq!(
        source_field(&mut h, s, "feed", "value"),
        Value::list(vec![record(&[("label", Value::text("first-inbox")), ("at", Value::Time(1000.0))])])
    );
    assert_eq!(source_field(&mut h, s, "feed", "more"), Value::Boolean(true));
    h.time = 1011.0;
    let task = h.rt.page_task(
        &mut *h.host,
        h.time,
        PaginationRequest {
            owner: s,
            name: "feed",
            start: false,
            measurement: PaginationMeasurement {
                scroller: Some(s),
                offset: crate::layout::Point::ZERO,
                size: crate::layout::Size::new(200.0, 200.0),
            },
        },
    );
    assert!(no_http(&task));
    assert_eq!(h.rt.sample_due(), Some(1021.0));
    advance(&mut h, 1020.0);
    assert_eq!(source_field(&mut h, s, "feed", "paging"), Value::Boolean(true));
    advance(&mut h, 1021.0);
    assert_eq!(
        source_field(&mut h, s, "feed", "value"),
        Value::list(vec![
            record(&[("label", Value::text("first-inbox")), ("at", Value::Time(1000.0))]),
            record(&[("label", Value::text("next-inbox")), ("at", Value::Time(1011.0))])
        ])
    );
    assert_eq!(source_field(&mut h, s, "feed", "more"), Value::Boolean(false));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn sampled_stream_chunks_settle_separately_and_forced_streaming_stays_open() {
    let design = "thing s\n  state.local: { $h: handle<stream<{ text: text }>>?, $seen: list<text> = [], $count = 0, $done = 0, $cancel = false }\n  interaction.pointer.click: set $h = invoke words()\n  interaction.pointer.context: cancel $h\n  content.text.value: $h == none ? \"none\" : \"{$h.status}\"\n  network.stream($h): [add event.text to $seen, increment $count, if $cancel and $count == 2 then cancel $h]\n  network.response($h): increment $done\n";
    let contract = "action words(): stream<{ text: text }>\n";
    let samples = [(
        "samples/words.dsn",
        "sample words\n  chunks: [{ text: \"one\" }, { text: \"two\" }, { text: \"three\" }]\n  delay: 10ms\n  interval: 5ms\n",
    )];
    let options = SampleOptions {
        statuses: [(Rc::from("words"), Value::symbol("streaming"))].into_iter().collect(),
        ..SampleOptions::default()
    };
    let mut h = sampled(design, contract, &samples, options, Vec::new());
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("pending"));
    advance(&mut h, 1026.0);
    assert_eq!(h.state(s, "seen"), Value::list(vec![Value::text("one")]));
    advance(&mut h, 1036.0);
    assert_eq!(
        h.state(s, "seen"),
        Value::list(vec![Value::text("one"), Value::text("two"), Value::text("three")])
    );
    assert_eq!(h.state(s, "count"), Value::Number(3.0));
    assert_eq!(h.state(s, "done"), Value::Number(0.0));
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("streaming"));
    assert_eq!(h.rt.sample_due(), None);
    h.fire(s, "interaction.pointer.context", Payload::none());
    assert_eq!(h.state(s, "done"), Value::Number(1.0));
    let cancel_design = design.replace("$cancel = false", "$cancel = true");
    let mut cancelled = sampled(&cancel_design, contract, &samples, SampleOptions::default(), Vec::new());
    let s = cancelled.find("screens/s.dsn#s");
    cancelled.click(s);
    advance(&mut cancelled, 2000.0);
    assert_eq!(
        cancelled.state(s, "count"),
        Value::Number(2.0),
        "the second chunk callback cancels before the third logical task"
    );
    assert_eq!(cancelled.state(s, "done"), Value::Number(1.0));
    assert_eq!(cancelled.leaf(s, "content.text.value"), Value::text("cancelled"));
}

#[test]
fn sampled_progress_uses_the_actual_frame_time_and_declared_progress_flag() {
    let design = "thing s\n  state.local: { $h: handle<text>? }\n  state.derived: { $proof = self.data.package.files[\"proof.bin\"] }\n  lifecycle.create: set $h = invoke upload(file: $proof)\n  content.text.value: $h == none ? \"none\" : \"{$h.status}:{$h.progress}\"\n";
    let mut h = sampled(
        design,
        "action upload(file: file): text\n  progress: true\n",
        &[("samples/upload.dsn", "sample upload\n  result: \"done\"\n  delay: 400ms\n")],
        SampleOptions::default(),
        vec![("proof.bin".into(), vec![b'x'])],
    );
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("pending:0"));
    assert!(h.rt.sample_progressing());
    assert!(no_http(&h.launched));
    h.rt.sample_progress(&mut *h.host, 1100.0);
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("pending:0.25"));
    advance(&mut h, 1400.0);
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("success:1"));
    assert!(!h.rt.sample_progressing());
    assert!(h.diagnostics().is_empty());
}

#[test]
fn sampled_forced_errors_cancellation_and_missing_members_use_sample_rules() {
    let source = "thing s\n  state.local: { $h: handle<text>?, $none: handle<none>? }\n  data.binding: { $feed = feed(), $empty = absent() }\n  interaction.pointer.click: set $h = invoke work()\n  interaction.pointer.double-click: set $h = invoke missing()\n  interaction.pointer.context: set $none = invoke noop()\n  content.text.value: $h == none ? \"none\" : $h.error == none ? \"{$h.status}\" : \"{$h.status}:{$h.error.message}\"\n  accessibility.label: $none == none ? \"unset\" : \"{$none.status}\"\n";
    let options = SampleOptions {
        statuses: [
            (Rc::from("feed"), Value::symbol("error")),
            (Rc::from("work"), Value::symbol("cancelled")),
        ]
        .into_iter()
        .collect(),
        ..SampleOptions::default()
    };
    let mut h = sampled(
        source,
        "data feed(): list<text>\ndata absent(): list<text>\naction work(): text\naction missing(): text\naction noop(): none\n",
        &[
            (
                "samples/feed.dsn",
                "sample feed\n  value: [\"ok\"]\n  error: { kind: denied, message: \"blocked\" }\n  delay: 20ms\n",
            ),
            ("samples/work.dsn", "sample work\n  result: \"ok\"\n  delay: 20ms\n"),
        ],
        options,
        Vec::new(),
    );
    let s = h.find("screens/s.dsn#s");
    assert_eq!(source_field(&mut h, s, "feed", "status"), Value::symbol("loading"));
    advance(&mut h, 1000.0);
    assert_eq!(source_field(&mut h, s, "empty", "status"), Value::symbol("empty"));
    advance(&mut h, 1020.0);
    assert_eq!(source_field(&mut h, s, "feed", "status"), Value::symbol("error"));
    h.click(s);
    let due = h.rt.sample_due().unwrap();
    advance(&mut h, due);
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("cancelled"));
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    let time = h.time;
    advance(&mut h, time);
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("error:No sample"));
    h.fire(s, "interaction.pointer.context", Payload::none());
    let time = h.time;
    advance(&mut h, time);
    assert_eq!(h.leaf(s, "accessibility.label"), Value::text("success"));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn sample_data_override_keeps_delay_and_forced_loading_holds_its_source_open() {
    let options = SampleOptions {
        data: [(Rc::from("feed"), Value::list(vec![Value::text("override")]))].into_iter().collect(),
        statuses: [(Rc::from("held"), Value::symbol("loading"))].into_iter().collect(),
    };
    let mut h = sampled(
        "thing s\n  data.binding: { $feed = feed(), $held = held() }\n",
        "data feed(): list<text>\ndata held(): list<text>\n",
        &[
            ("samples/feed.dsn", "sample feed\n  value: [\"original\"]\n  delay: 25ms\n"),
            ("samples/held.dsn", "sample held\n  value: [\"never\"]\n  delay: 10ms\n"),
        ],
        options,
        Vec::new(),
    );
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.rt.sample_due(), Some(1025.0));
    advance(&mut h, 1024.0);
    assert_eq!(source_field(&mut h, s, "feed", "value"), Value::list(Vec::new()));
    advance(&mut h, 1025.0);
    assert_eq!(source_field(&mut h, s, "feed", "value"), Value::list(vec![Value::text("override")]));
    assert_eq!(source_field(&mut h, s, "held", "status"), Value::symbol("loading"));
    assert_eq!(h.rt.sample_due(), None);
    assert!(h.diagnostics().is_empty());
}
