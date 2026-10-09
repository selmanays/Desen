//! Files a shell would return after the user chooses a project folder.

use desen_core::base::archive::Archive;
use desen_frame::{DataPart, DataReply, File, ReplyValue};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FILE: AtomicU64 = AtomicU64::new(1);

pub fn open_reply(request: u64, archive: &[u8]) -> DataReply {
    let DataPart::End { value: files } = directory_reply(request, archive).part else {
        panic!("the fixture files");
    };
    DataReply { request, part: DataPart::End { value: ReplyValue::Record(vec![("files".into(), files)]) } }
}

pub fn directory_reply(request: u64, archive: &[u8]) -> DataReply {
    let files = Archive::read(archive).expect("the fixture archive").into_entries();
    DataReply {
        request,
        part: DataPart::End {
            value: ReplyValue::Record(
                files
                    .into_iter()
                    .map(|entry| {
                        let name = entry.path.rsplit('/').next().expect("a file name").to_string();
                        let file = File {
                            reference: NEXT_FILE.fetch_add(1, Ordering::Relaxed),
                            name,
                            mime_type: String::new(),
                            size: entry.bytes.len() as u64,
                            bytes: Some(entry.bytes),
                        };
                        (entry.path, ReplyValue::File(file))
                    })
                    .collect(),
            ),
        },
    }
}
