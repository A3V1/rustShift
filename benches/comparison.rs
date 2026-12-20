use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use rustshift::{compare::compare, config::Config, engine::Capture};
use std::{collections::BTreeMap, hint::black_box};

fn comparison(c: &mut Criterion) {
    let config = Config::default();
    let expected = Capture {
        status: 200,
        headers: BTreeMap::from([("content-type".into(), vec![b"application/json".to_vec()])]),
        body: br#"{"result":[1,2,3],"ok":true}"#.to_vec(),
        original_body_hash: None,
        elapsed_us: 0,
        first_byte_us: None,
        first_event_us: None,
    };
    let mut actual = expected.clone();
    actual.body = br#"{"ok":true,"result":[1,2,4]}"#.to_vec();
    let mut group = c.benchmark_group("json_comparison");
    for count in [100, 1_000, 20_000] {
        group.throughput(Throughput::Elements(count));
        group.bench_with_input(BenchmarkId::from_parameter(count), &count, |b, &count| {
            b.iter(|| {
                for _ in 0..count {
                    black_box(compare(&expected, &actual, &config));
                }
            });
        });
    }
    group.finish();
}

criterion_group!(benches, comparison);
criterion_main!(benches);
