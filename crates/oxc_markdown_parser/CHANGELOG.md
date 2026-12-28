# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.0.9](https://github.com/oxc-project/oxc-markdown-parser/compare/oxc-markdown-parser-v0.0.8...oxc-markdown-parser-v0.0.9) - 2026-12-28

### Fixed

- *(parser)* start an HTML block only at a tag name that starts with a letter ([#83](https://github.com/oxc-project/oxc-markdown-parser/pull/83))

### Other

- benchmark the parser with Seabed ([#78](https://github.com/oxc-project/oxc-markdown-parser/pull/78))

## [0.0.8](https://github.com/oxc-project/oxc-markdown-parser/compare/oxc-markdown-parser-v0.0.7...oxc-markdown-parser-v0.0.8) - 2026-12-24

### Added

- *(parser)* keep an MDX expression as written, and tell its lines inside a literal ([#75](https://github.com/oxc-project/oxc-markdown-parser/pull/75))
- *(parser)* parse MDX ESM ([#68](https://github.com/oxc-project/oxc-markdown-parser/pull/68))
- *(parser)* parse MDX JSX ([#67](https://github.com/oxc-project/oxc-markdown-parser/pull/67))
- *(parser)* parse MDX expressions ([#66](https://github.com/oxc-project/oxc-markdown-parser/pull/66))
- *(parser)* lift the indent limits in MDX mode ([#64](https://github.com/oxc-project/oxc-markdown-parser/pull/64))

### Fixed

- *(parser)* end a `return` or `debugger` in MDX's JavaScript at its line break ([#74](https://github.com/oxc-project/oxc-markdown-parser/pull/74))

### Other

- *(parser)* give everything only MDX has the `Mdx` prefix ([#76](https://github.com/oxc-project/oxc-markdown-parser/pull/76))
- *(differential)* record two more divergences, and fuzz the spans of MDX ([#73](https://github.com/oxc-project/oxc-markdown-parser/pull/73))
- keep in AGENTS.md only what the code does not say ([#71](https://github.com/oxc-project/oxc-markdown-parser/pull/71))
- *(parser)* gather what only MDX has in src/mdx ([#69](https://github.com/oxc-project/oxc-markdown-parser/pull/69))

## [0.0.7](https://github.com/oxc-project/oxc-markdown-parser/compare/oxc-markdown-parser-v0.0.6...oxc-markdown-parser-v0.0.7) - 2026-12-23

### Fixed

- *(parser)* give a `|` row its cell, and count columns in characters ([#72](https://github.com/oxc-project/oxc-markdown-parser/pull/72))
- *(parser)* let a lazy line be a table header ([#63](https://github.com/oxc-project/oxc-markdown-parser/pull/63))

## [0.0.6](https://github.com/oxc-project/oxc-markdown-parser/compare/oxc-markdown-parser-v0.0.5...oxc-markdown-parser-v0.0.6) - 2026-12-09

### Other

- *(parser)* find a line's end with memchr2 ([#59](https://github.com/oxc-project/oxc-markdown-parser/pull/59))
- *(parser)* check a leaf for ASCII once, and try a literal email only where one can start ([#58](https://github.com/oxc-project/oxc-markdown-parser/pull/58))

## [0.0.5](https://github.com/oxc-project/oxc-markdown-parser/compare/oxc-markdown-parser-v0.0.4...oxc-markdown-parser-v0.0.5) - 2026-12-02

### Other

- *(parser)* skip bytes no inline construct can start with via a byte-class table ([#53](https://github.com/oxc-project/oxc-markdown-parser/pull/53))
- *(parser)* reuse inline scratch buffers across paragraphs ([#52](https://github.com/oxc-project/oxc-markdown-parser/pull/52))
- *(rust)* bump toolchain to 1.100.0 and MSRV to 1.98.0 ([#47](https://github.com/oxc-project/oxc-markdown-parser/pull/47))
- *(parser)* skip text no inline construct can start in ([#41](https://github.com/oxc-project/oxc-markdown-parser/pull/41))

## [0.0.4](https://github.com/oxc-project/oxc-markdown-parser/compare/oxc-markdown-parser-v0.0.3...oxc-markdown-parser-v0.0.4) - 2026-11-02

### Other

- *(parser)* skip autolink literal attempts that cannot match ([#40](https://github.com/oxc-project/oxc-markdown-parser/pull/40))
- consolidate docs into AGENTS.md ([#38](https://github.com/oxc-project/oxc-markdown-parser/pull/38))

## [0.0.3](https://github.com/oxc-project/oxc-markdown-parser/compare/oxc-markdown-parser-v0.0.2...oxc-markdown-parser-v0.0.3) - 2026-10-02

### Added

- *(parser)* add lexical::table_delimiter_activates ([#28](https://github.com/oxc-project/oxc-markdown-parser/pull/28))

### Other

- *(parser)* correct HtmlBlock end conditions ([#23](https://github.com/oxc-project/oxc-markdown-parser/pull/23))

## [0.0.2](https://github.com/oxc-project/oxc-markdown-parser/compare/oxc-markdown-parser-v0.0.1...oxc-markdown-parser-v0.0.2) - 2026-09-24

### Added

- *(parser)* add `math_text_single_dollar`, off by default ([#21](https://github.com/oxc-project/oxc-markdown-parser/pull/21))

## [0.0.1](https://github.com/oxc-project/oxc-markdown-parser/compare/oxc-markdown-parser-v0.0.0...oxc-markdown-parser-v0.0.1) - 2026-09-18

### Fixed

- *(parser)* interrupt paragraph only with complete liquid tag ([#18](https://github.com/oxc-project/oxc-markdown-parser/pull/18))

### Other

- *(parser)* record how to handle JS-like part in MDX ([#16](https://github.com/oxc-project/oxc-markdown-parser/pull/16))

## [0.0.0](https://github.com/oxc-project/oxc-markdown-parser/releases/tag/oxc-markdown-parser-v0.0.0) - 2026-09-15

### Added

- *(parser)* export more parser contract ([#11](https://github.com/oxc-project/oxc-markdown-parser/pull/11))
- *(parser)* export inline::attention ([#10](https://github.com/oxc-project/oxc-markdown-parser/pull/10))
- *(parser)* support container directive on any name-like fence ([#9](https://github.com/oxc-project/oxc-markdown-parser/pull/9))
- *(parser)* expose `unicode`, add `decode::destination` ([#7](https://github.com/oxc-project/oxc-markdown-parser/pull/7))

### Fixed

- *(parser)* extend blockquote span over trailing marker-only blank lines ([#8](https://github.com/oxc-project/oxc-markdown-parser/pull/8))

### Other

- *(parser)* split modules ([#13](https://github.com/oxc-project/oxc-markdown-parser/pull/13))
- *(all)* fix up ([#4](https://github.com/oxc-project/oxc-markdown-parser/pull/4))
- init
