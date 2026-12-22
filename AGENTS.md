# AGENTS.md - AI Assistant Guide for oxc-markdown-parser

A CommonMark + GFM + MDX v3 (via construct toggles) parser producing a span-faithful, style-preserving typed AST.
It is the parsing layer for a Prettier-compatible markdown formatter.

## The one rule

Parse behavior targets micromark, except where micromark is plainly wrong.

micromark is what Prettier parses with; matching its structure is what makes the formatter's output comparable.
Its quirks are reproduced by default, spec prose notwithstanding: run `just differential` before "fixing" one, and pin the behavior with a fixture instead.

Whether a quirk is kept or dropped is decided by three questions, in order, plus two overrides;
every drop is an entry in `DIVERGENCES.md` naming the deciding question, with a reproducible example, exempted by shape in the differential runner.
Kept quirks that were weighed are listed there too, so the question is not reopened.

- 1: Is there a norm?
  - CommonMark and GFM have the spec and cmark.
  - A Prettier extension (liquid, wiki link, math, directive) has none;
    - its own definition is the norm: README grammar, tests, explicit intent in the code.
- 2: Does micromark deviate from it?
  - If not, keep; nothing to decide.
- 3: Is the deviation intent or accident?
   - Intent is backed by a test, a changelog entry, an issue, or explicit code (`interrupt ? ok`): keep.
   - Accident is a by-product of the machinery (UTF-16 code units, negative codes, a flag's lifetime, a missed branch) with an unambiguous tree under the norm: drop.

Overrides, decided before question 3:

- The difference never reaches Prettier's output?
  - follow the norm; mimicry buys nothing.
- Prettier's own output is broken there (not idempotent, or content changes)?
  - drop; nobody can depend on it.

When in doubt, keep: a drop needs grounds, a keep does not.

## Dialects

Markdown grammars are open-ended (VitePress, Docusaurus, Pandoc, kramdown, Obsidian, ...);
this parser does not learn them, and takes no list of plugins or flavors.

A construct is added only when:

- micromark, or a Prettier extension, parses it (the oracle set),
- or GitHub renders it (GFM, alerts).

Everything else is the formatter's problem, solved without grammar:
plain text is never escaped, and a fixed list of line shapes keeps its source line boundaries.

`lexical::line_start` (what a line would open) and `attention` (`classify`: whether a `*` / `_` run can open or close; `pairs`: which nodes a sequence of runs forms) are the parser's half of that contract.

One exception: the `:::` container directive's opening line.
The construct is in the oracle set (micromark-extension-directive), but its fence line is kept verbatim
(dialects disagree on what follows the colons: `:::name[label]{attrs}`, `::: name title`, `::: {.class}`),
so the opener accepts any name-like start instead of one grammar (`DIVERGENCES.md` "Container directive openers").

## Architecture

Two phases, three steps:

1. Block phase (`src/block/engine/`): cmark-style container-stack line loop.
   `mod.rs` sequences the per-line steps, `open.rs` / `close.rs` open and close blocks, `state.rs` holds the enums;
   `table.rs`, `liquid.rs` and `mdx.rs` (tags, expressions and ESM) are the extension constructs with their own continuation rules.
   `src/block/probe.rs` is the single table of block starts (priority-ordered, construct-gated); every "what does this line open" question goes through it,
   `src/block/lexical.rs` included (the public facade for formatters).
   A new block construct is one `Start` variant, one probe row, one opener, one scanner in `src/block/scan/`.
   Output is an IR tree (`block/ir.rs`) of logical-line `Segment`s: container prefixes stripped, leading whitespace of continuation lines kept (code spans need it).
   Definitions are stripped at paragraph close (`block/refdef.rs`); their labels go to the `RefMap`.
2. Build (`src/block/build.rs`): IR to arena AST, span-derived facts (list tightness, task checkboxes), the inline phase per leaf.
3. Inline phase (`src/inline/`): micromark-shaped tokenizer over the joined logical text (`src/input.rs` maps offsets back to the source).
   Code spans, autolinks, raw HTML, the extensions (`extension.rs`) and MDX (`mdx.rs`) resolve immediately;
   `*_~` runs and brackets are recorded and resolved by `emphasis.rs` / `link.rs`, the tree is built once at the end (`lower.rs`).
   A scan that can fail far from where it started caches the dead end (`liquid_exhausted`, `wiki_dead`, `not_trail_until`).

What only MDX has is in `src/mdx/`. Each phase calls it from an `mdx.rs` of its own, which holds what needs the phase's state; it calls neither phase.
- `js.rs`: the JavaScript lexer that finds where an expression or an ESM block ends, a line at a time
- `jsx.rs`: the tag grammar, a line at a time
- `directive.rs`: the `{…}` that must not be read as an expression, a text or leaf directive's attributes
- `run.rs`: tags and expressions alone on their lines
- `nodes.rs`: the AST nodes. Tags are found one by one, as micromark does, and become elements while either phase builds a parent's children

Shared grammar lives once, in `src/syntax/`:
- `link_target.rs`: destination / title / label scanning for refdefs and inline links
- `liquid.rs`: `{% %}` / `{{ }}` delimiters for the flow and text constructs
- `html.rs::tag_end`: the tag grammar past the name (attributes, `>`), block + inline tags
- `unicode.rs`: whitespace / punctuation classes (flanking, directive names)
- `decode.rs` (+ `entities.rs`): escapes + entities, public
- `label.rs`: label normalization, public

## Invariants

- Spans are original-source offsets, via exact per-line maps, never arithmetic across lines of a rebuilt buffer.
- No cooked values in the AST.
  Consumers slice raw source through spans; `decode` / `label` are the shared cookers.
  Style facts (markers, fence chars, break kinds, reference kinds, lazy lines) are first-class fields.
- Formatter policy stays out (sentence splitting, CJK classification, alignment).
  The AST records lexical facts only, e.g. `Text::contains_cjk`.
- MD and MDX are one parser.
  Dialects are `Constructs` toggles (`src/options.rs`); the `<` / `{` decision points are the MDX hook sites,
  and `Cursor::flow_start` is the one column limit, which goes with indented code.
  The API is always `(ast, Vec<Diagnostic>)`; markdown mode is structurally diagnostic-free.

## Testing

| Command | Covers |
| --- | --- |
| `cargo test` | unit tests, AST snapshots (`tests/ast.rs`), span invariants (`tests/spans.rs`) |
| `cargo insta review` | accept snapshot changes after an intentional AST change |
| `just conformance` | CommonMark spec.json + GFM spec.txt, HTML output, snapshot-pinned |
| `cargo run -p conformance -- <N>` | one example (`g<N>` for GFM) |
| `just differential [count] [seed] [dialect]` | structural fuzz against mdast (micromark in the Prettier composition; `mdx`: with MDX v3's changes) |
| `just fuzz-panic` | multibyte / boundary char soups, any panic fails |

First run: `npm i` in `tasks/differential`; `just conformance` fetches its suite files itself.

- The HTML suites never see spans, segment padding, lazy lines or reference kinds.
  `tests/fixtures/**/*.{md,mdx}` pins that layer: small per-construct files (`block/`, `inline/`, `hazards/`, and `mdx/` in MDX mode), one compact tree each.
  Add a fixture when a change touches spans or style facts; do not copy the spec suite.
- `tests/common/mod.rs` destructures every node exhaustively,
  so a new AST field fails to compile there until it is classified.
- The conformance pin is bidirectional:
  a newly passing example also fails the run until the snapshot is committed.
- The differential runner compares an mdast-shaped signature of both trees (`tasks/render/src/sig.rs`, `tasks/differential/mdast.mjs`).
  Outside the signature, so not under test:
  a directive fence's `[label]` (a paragraph child to mdast, part of our verbatim fence line),
  and the line after a task-list checkbox with nothing else on it (mdast keeps all but one character of that whitespace as text; our paragraph starts at the content, so a soft break there is ours alone).
  JavaScript that acorn rejects is not compared: our parser does not validate it (the formatter does, and must fail the file).
  It exempts mismatches by input shape (`QUIRKS` in `run.ts`, one per `DIVERGENCES.md` section).
- The MDX oracle is `@mdx-js/mdx` v3's grammar, not Prettier's (its stable MDX is v1), over the extensions `Constructs::mdx` keeps.
- The markdown oracle mirrors Prettier's parser composition (`mdast.mjs`);
  the two pieces Prettier does not publish (`liquid.mjs`, `html-text.mjs`) are vendored verbatim under a header naming the Prettier commit.
  Neither check runs in CI; both are for bumping Prettier, by hand:
  `just vendor-check` diffs them against that commit, `just vendor-drift` diffs the commit against Prettier `main` for those files and the composition.
  Bumping means re-copying the file, updating the header, and re-reading `parse-markdown.js` for composition changes.
  The oracle's npm versions are pinned exactly to Prettier's `package.json` at that commit and excluded from Renovate; bump them by hand in the same step.
  Shapes exempt, they do not verify: watch the per-quirk counters; a regression on a quirk-shaped input hides there.
