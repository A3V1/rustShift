//! Single-threaded browser bridge. Both builds compile the same model and comparator.
#[path = "../../src/compare.rs"]
pub mod compare;
#[path = "../../src/model.rs"]
mod model;

use model::{Capture, Config};
use serde::Deserialize;
use std::cell::RefCell;

#[derive(Deserialize)]
struct Response {
    status: u16,
    content_type: String,
}

impl Response {
    fn capture(self, body: &[u8]) -> Capture {
        let mut result = Capture {
            status: self.status,
            body: body.to_vec(),
            headers: Default::default(),
            original_body_hash: None,
            elapsed_us: 0,
            first_byte_us: None,
            first_event_us: None,
        };
        if !self.content_type.is_empty() {
            result
                .headers
                .insert("content-type".into(), vec![self.content_type.into_bytes()]);
        }
        result
    }
}

#[derive(Deserialize)]
struct Comparison {
    source: Response,
    target: Response,
    rules: Config,
}

// Input is a JSON envelope followed by two unmodified response bodies.
// The returned bytes remain valid until the next call into this instance.
thread_local! {
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[no_mangle]
pub extern "C" fn reserve_input(size: usize) -> *mut u8 {
    BUFFER.with_borrow_mut(|bytes| {
        bytes.resize(size, 0);
        bytes.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn compare_responses(meta: usize, source_len: usize) -> usize {
    BUFFER.with_borrow_mut(|bytes| {
        let Some((header, bodies)) = bytes.split_at_checked(meta) else {
            return 0;
        };
        let Some((left, right)) = bodies.split_at_checked(source_len) else {
            return 0;
        };
        let Ok(request) = serde_json::from_slice::<Comparison>(header) else {
            return 0;
        };
        let result = compare::compare(
            &request.source.capture(left),
            &request.target.capture(right),
            &request.rules,
        );
        bytes.clear();
        serde_json::to_writer(&mut *bytes, &result).expect("serializable differences");
        bytes.len()
    })
}

#[no_mangle]
pub extern "C" fn output() -> *const u8 {
    BUFFER.with_borrow(|bytes| bytes.as_ptr())
}
