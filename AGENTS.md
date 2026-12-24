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

In MDX mode the target is `@mdx-js/mdx` v3, not Prettier's MDX, which is v1.

## Dialects

Markdown grammars are open-ended (VitePress, Docusaurus, Pandoc, kramdown, Obsidian, ...);
this parser does not learn them, and takes no list of plugins or flavors.

A construct is added only when:

- micromark, or a Prettier extension, parses it (the oracle set),
- or GitHub renders it (GFM, alerts).

Everything else is the formatter's problem, solved without grammar:
plain text is never escaped, and a fixed list of line shapes keeps its source line boundaries.

`lexical` and `attention` are the parser's half of that contract.

One exception: the opening line of a `:::` container directive is kept verbatim,
because the dialects disagree on its grammar.

## Working on the code

The module docs (`//!`) say how the code works: start at `parser.rs`, then the `mod.rs` of `block/`, `inline/`, `mdx/` and `syntax/`.
`ast.rs` says what the AST records, and what it leaves to a formatter.
Do not repeat them here: this file is for what the code cannot say.

Any input should take linear time.
A scan that can fail far from where it started remembers that it did (`Tokenizer::wiki_dead`), and a ceiling that stays is documented at the function.

## Testing

`justfile` has the commands, and each runner's header says what it compares.

- Any change to parsing: `cargo test`, `just conformance`, and `just differential` and `just fuzz-panic` for both dialects.
- A change to spans or style facts needs a fixture in `tests/fixtures/`, small and about one construct: no other suite sees them.
  Do not copy the spec suites there.
- An exemption in the differential runner hides every input of its shape, a regression included.
  Keep the shape narrow, and look at the per-quirk counters.
- `tasks/differential/vendor.ts` says how to bump Prettier.
