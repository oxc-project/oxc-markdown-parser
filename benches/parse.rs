use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use oxc_markdown_parser::{Allocator, Parser, ParserOptions};

fn bench_parser(c: &mut Criterion) {
    let mut group = c.benchmark_group("parse");
    let fixtures = [
        ("article.md", ParserOptions::markdown(), include_str!("../benchmark/fixtures/article.md")),
        ("gfm.md", ParserOptions::markdown(), include_str!("../benchmark/fixtures/gfm.md")),
        ("page.mdx", ParserOptions::mdx(), include_str!("../benchmark/fixtures/page.mdx")),
    ];
    for (name, options, source) in fixtures {
        group.throughput(Throughput::Bytes(source.len() as u64));
        group.bench_with_input(BenchmarkId::from_parameter(name), &source, |b, source| {
            b.iter(|| {
                let allocator = Allocator::default();
                let ret = Parser::with_options(&allocator, black_box(source), options).parse();
                assert!(ret.diagnostics.is_empty());
                black_box(ret);
            });
        });
    }
    group.finish();
}

criterion_group!(benches, bench_parser);
criterion_main!(benches);
