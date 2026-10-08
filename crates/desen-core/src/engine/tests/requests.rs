use super::package::{MANIFEST, loaded};
use super::*;
use desen_frame::message::{DataPart, DataReply, ReplyValue};

#[test]
fn picker_requests_and_data_replies_cross_the_engine_message_boundary() {
    let source = "thing app\n  geometry.size.width: 100\n  geometry.size.height: 100\n  interaction.pointer.click: set $h = invoke system.directory.open()\n  network.response($h): [set $seen = event.status, increment $responses]\n  state.local: { $h: handle<map<file>>?, $seen: symbol = pending, $responses = 0 }\n";
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", source.as_bytes())]);
    click(&mut engine, 4.0, 1, 20.0, 20.0);
    let out = tick(&mut engine, 5.0);
    assert!(out.requests.contains(&Request::DirectoryOpen { id: 1 }));
    engine.send(Message {
        t: 6.0,
        body: MessageBody::Data(DataReply {
            request: 1,
            part: DataPart::End { value: ReplyValue::Record(vec![]) },
        }),
    });
    let out = tick(&mut engine, 7.0);
    assert_eq!(engine.state("screens/app.dsn#app", "seen"), Some(Value::symbol("success")));
    assert_eq!(engine.state("screens/app.dsn#app", "responses"), Some(Value::Number(1.0)));
    assert!(out.diagnostics.is_empty());
    engine.send(Message {
        t: 8.0,
        body: MessageBody::Data(DataReply { request: 1, part: DataPart::Cancelled }),
    });
    tick(&mut engine, 9.0);
    assert_eq!(engine.state("screens/app.dsn#app", "responses"), Some(Value::Number(1.0)));
}
