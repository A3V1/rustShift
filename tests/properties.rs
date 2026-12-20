use proptest::prelude::*;
use rustshift::{
    compare::{compare, SseDecoder},
    config::Config,
    engine::Capture,
};
use std::collections::BTreeMap;

fn json(body: Vec<u8>) -> Capture {
    Capture {
        status: 200,
        headers: BTreeMap::from([(
            "content-type".to_owned(),
            vec![b"application/json".to_vec()],
        )]),
        body,
        original_body_hash: None,
        elapsed_us: 0,
        first_byte_us: None,
        first_event_us: None,
    }
}

proptest! {
    #[test]
    fn sse_fuzz_chunking(bytes in proptest::collection::vec(any::<u8>(), 0..2048), size in 1..128usize) {
        let mut input=b"data: start\r\n\r\n".to_vec();
        input.extend(bytes);
        input.extend(b"\r\ndata: end\n\n");
        let expected=SseDecoder::default().feed(&input);
        let mut decoder=SseDecoder::default();
        let actual: Vec<_>=input.chunks(size).flat_map(|chunk|decoder.feed(chunk)).collect();
        prop_assert_eq!(actual,expected);
    }

    #[test]
    fn json_fuzz_symmetry(left in proptest::collection::vec(any::<u8>(),0..512),right in proptest::collection::vec(any::<u8>(),0..512)) {
        let (a,b,c)=(json(left),json(right),Config::default());
        prop_assert!(compare(&a,&a,&c).is_empty());
        prop_assert_eq!(compare(&a,&b,&c).is_empty(),compare(&b,&a,&c).is_empty());
    }

    #[test]
    fn json_fuzz_structure(fields in proptest::collection::btree_map(".{0,20}", any::<i64>(), 0..20)) {
        let compact=json(serde_json::to_vec(&fields).unwrap());
        let pretty=json(serde_json::to_vec_pretty(&fields).unwrap());
        prop_assert!(compare(&compact,&pretty,&Config::default()).is_empty());
    }
}
