# Divergences from micromark

micromark is the oracle, as `mdast-util-from-markdown` exposes it (the tree Prettier consumes).
Each entry below is a place where we deliberately do not match it, with the input that shows it.
`decided by:` is the question from the rule in `AGENTS.md` that settled it
(norm, deviation, intent-or-accident, or one of the two overrides);
`runner:` is the `QUIRKS` name in `tasks/differential/run.ts` that exempts the shape.
The kept quirks that were weighed the same way close the file.

Inputs are markdown blocks (fenced with `~~~~` so inner backtick fences survive);
outputs are shown as HTML for readability, with `<!-- micromark -->` / `<!-- ours -->` labels
(the runner itself compares tree signatures).
Inputs are literal and copy-pasteable; where trailing spaces, tabs or a final line ending matter, the prose says so, since an editor that trims whitespace would hide it.

micromark's HTML compiler adds line-ending quirks of its own (dropped or glued line endings around blocks inside list items and footnote definitions);
those never reach the tree and are not listed here.

## Trailing deep-blank lines of indented code

The spec drops trailing blank lines of indented code;
micromark keeps a whitespace-only line of four-plus columns as content.
Prettier prints that line, then trims its trailing whitespace, so it is not idempotent there; we keep the spec.
The second input line is six spaces.
`decided by: override, Prettier's output is not idempotent`
`runner: deep-blank after indented code`

~~~~markdown
    a
      
b
~~~~

```html
<!-- micromark: two spaces on the blank line -->
<pre><code>a
  
</code></pre>
<!-- commonmark.js, ours -->
<pre><code>a
</code></pre>
```

## Indented code split after a container closes

An indented code block opened on the line that closes a blockquote or list item by container mismatch
ends after that one line in micromark; the next indented line opens a second code block.
The spec (and cmark) keep one block, and so do we.
Prettier prints the two blocks with a blank line between, which re-parses as a single block with a blank line inside:
the content changes.
Unreported upstream.
`decided by: override, Prettier's output changes the content`
`runner: indented code split after container close`

~~~~markdown
>
    a
    b
~~~~

```html
<!-- micromark -->
<blockquote>
</blockquote>
<pre><code>a
</code></pre>
<pre><code>b
</code></pre>
<!-- cmark, ours -->
<blockquote>
</blockquote>
<pre><code>a
b
</code></pre>
```

## Fenced code meta keeps trailing whitespace

micromark's `codeFencedFenceMeta` token runs to the line ending, trailing spaces and tabs included,
so `code.meta` ends with them; our info span ends at the last non-blank character.
Math fences (`$$ meta `) behave the same on both sides.
Prettier prints `lang meta` and trims the line, so the difference never reaches its output.
The input's fence line ends with two spaces.
`decided by: override, never reaches Prettier's output`
`runner: fence meta trailing whitespace`

~~~~markdown
```a b  
x
```
~~~~

```html
<!-- micromark: meta "b  " -->
<pre><code class="language-a">x
</code></pre>
<!-- ours: meta "b" -->
<pre><code class="language-a">x
</code></pre>
```

## Astral punctuation

micromark classifies UTF-16 code units, so an astral character (an emoji, a supplementary-plane symbol) is a lone surrogate to its flanking rules: never punctuation.
The spec's flanking rules classify Unicode punctuation and symbols (categories P and S), astral planes included; we follow the spec (`syntax/unicode.rs`).
Prettier prints the emphasis micromark finds; the fixed tree is the spec's.
Unreported upstream.
`decided by: accident (UTF-16 code units)`
`runner: astral punctuation`

~~~~markdown
a*😀*b
~~~~

```html
<!-- micromark -->
<p>a<em>😀</em>b</p>
<!-- cmark, ours -->
<p>a*😀*b</p>
```

## Astral characters before a tab

micromark counts a column for each UTF-16 code unit, so a tab after an astral character on the same line can end a column early.
A character is a code point in the spec, tab stops included; we follow the spec.
Of all block starts, only a footnote definition's label can put such a character before a tab that matters.
`decided by: accident (UTF-16 code units)`
`runner: none, no token has the shape`

The input has two tabs after the `-`.

~~~~markdown
[^😀]:-		x
~~~~

```html
<!-- micromark, in the definition's list item -->
<pre><code>x</code></pre>
<!-- ours, as for `[^é]:` -->
<pre><code> x</code></pre>
```

## List after indented code

An indented code block ends at the first non-indented line; nothing on that line interrupts anything.
micromark applies the paragraph-interrupt restriction to a list marker there (non-empty, ordered starts at 1), so `2. x` stays a paragraph.
Prettier prints the paragraph; the fixed tree is the spec's (`§5.2`, the restriction applies only when a paragraph is interrupted).
Unreported upstream.
`decided by: accident (the interrupt flag is set for indented code too)`
`runner: list after indented code`

~~~~markdown
    code
2. x
~~~~

```html
<!-- micromark -->
<pre><code>code
</code></pre>
<p>2. x</p>
<!-- cmark, ours -->
<pre><code>code
</code></pre>
<ol start="2">
<li>x</li>
</ol>
```

## List after a container opened on the same line

A blockquote (or list item) opening on a line closes the paragraph before it; inside the new container no paragraph is open, so a list marker there is a plain list start.
micromark's interrupt flag is line-level: it still restricts the marker after the container opened, so `2. b` stays paragraph text.
Prettier prints the paragraph; the fixed tree is the spec's.
Unreported upstream.
`decided by: accident (the interrupt flag lives for the whole line)`
`runner: list after a container opened on the same line`

~~~~markdown
a
> 2. b
~~~~

```html
<!-- micromark -->
<p>a</p>
<blockquote>
<p>2. b</p>
</blockquote>
<!-- cmark, ours -->
<p>a</p>
<blockquote>
<ol start="2">
<li>b</li>
</ol>
</blockquote>
```

## Failed liquid flow attempt poisons the interrupt flag

Prettier's own `micromark-extension-liquid` (vendored here).
A `{%` / `{{` line whose flow attempt fails leaves micromark's interrupt bookkeeping set,
so after the next leaf construct the following line is still parsed under the paragraph-interrupt restrictions.
Prettier 3.9+ misparses these the same way; we parse the line as the block start it is.
Prettier prints `2)` as paragraph text.
The `2)` line ends with two spaces.
`decided by: accident (the interrupt flag outlives the failed attempt); the extension is the norm`
`runner: liquid interrupt poisoning`

~~~~markdown
{%
<!-->
2)  
~~~~

```html
<!-- micromark -->
<p>{%</p>
<!-->
<p>2)</p>
<!-- ours -->
<p>{%</p>
<!-->
<ol start="2">
<li></li>
</ol>
```

## Container directive openers accept any name-like line

`micromark-extension-directive` opens a container only on `:::name`, optionally followed by `[label]` and `{attributes}`,
with nothing between the colons and the name and nothing after the attributes.
Our opener is 3+ colons, optional spaces / tabs, then an alphanumeric, `_`, `{` or `[` and anything to the end of the line:
that covers the VitePress / markdown-it-container form (`::: tip Custom Title`) and Pandoc's fenced div (`::: {.class}`),
which micromark reads as paragraphs.
The fence line is verbatim in the AST, so no dialect grammar is parsed; a bare `:::` or `:::)` is still not an opener.
Prettier has no directive construct (prettier/prettier#19662 would add micromark's).
`decided by: AGENTS.md "Dialects" (the one construct whose fence line is kept verbatim)`
`runner: loose directive opener`

~~~~markdown
::: tip Custom Title
x
:::
~~~~

```html
<!-- micromark: one paragraph -->
<p>::: tip Custom Title
x
:::</p>
<!-- ours: a container directive holding the paragraph -->
<p>x</p>
```

## Directive names accept tabs and astral characters

`micromark-extension-directive` tests tabs (a negative code in micromark) and astral characters (surrogates)
with Unicode predicates guarded by `code > -1`, so a tab counts as a name character and `:::😀` is a directive too.
We skip tabs after the colons (a name made only of tabs is no opener) and take an astral symbol as punctuation.
Prettier has no directive construct.
`decided by: accident (negative codes and surrogates in the Unicode predicates); the extension's grammar is the norm`
`runner: directive tab or astral name`

~~~~markdown
:::😀
x
~~~~

```html
<!-- micromark: a container directive named "😀", holding the paragraph -->
<p>x</p>
<!-- ours: no directive, one paragraph -->
<p>:::😀
x</p>
```

## Blank lines inside a directive make the enclosing list item loose

A directive's content is a lazily tokenized sub-document; its blank line endings surface at the enclosing list item,
which micromark then marks loose.
A blank line inside a nested blockquote or fence does not do that, and neither does one inside a directive for us.
Prettier has no directive construct.
`decided by: accident (the sub-document's blank line endings leak); the extension is the norm`
`runner: blank line in directive in item`

~~~~markdown
- a
  :::note
  b

  :::
~~~~

```html
<!-- micromark: loose -->
<ul>
<li>
<p>a</p>
<x-dir>b</x-dir>
</li>
</ul>
<!-- ours: tight -->
<ul>
<li>a
<x-dir>b</x-dir>
</li>
</ul>
```

## Directive interrupt drops footnote calls

A container-directive fence interrupting a paragraph makes that paragraph's footnote calls literal.
No other interrupter does this; we keep the call.
Prettier has no directive construct.
`decided by: accident (the sub-document boundary); the extension is the norm`
`runner: directive interrupt drops footnotes`

~~~~markdown
a [^1] b
::::a

[^1]: d
~~~~

```html
<!-- micromark -->
<p>a [^1] b</p>
<!-- ours -->
<p>a <sup>…</sup> b</p>
```

## Forward references to definitions inside directives

Directive content is a lazily subtokenized inner document,
so a reference before the directive does not see a definition inside it and stays text.
Prettier has no directive construct; our reference map resolves position-independently.
`decided by: accident (the sub-document boundary); the extension is the norm`
`runner: forward ref to def in directive`

~~~~markdown
x [l] y

::::a
[l]: /u
::::
~~~~

```html
<!-- micromark -->
<p>x [l] y</p>
<!-- ours -->
<p>x <a href="/u">l</a> y</p>
```

## Table right after a table in a container

A table in a container ends where the container does, and the line after it can be the header of another one.
micromark takes that line for a body row of the first table, and lets no lazy line be one,
so it is a paragraph, and its delimiter row with it.
GitHub reads two tables, as we do.
`decided by: accident (the check for a table above does not see that its container closed)`
`runner: table after a table in a container`

~~~~markdown
> a|b
> -|-
c|d
-|-
~~~~

```html
<!-- micromark -->
<blockquote>
<table><thead><tr><th>a</th><th>b</th></tr></thead></table>
</blockquote>
<p>c|d
-|-</p>
<!-- GitHub, ours -->
<blockquote>
<table><thead><tr><th>a</th><th>b</th></tr></thead></table>
</blockquote>
<table><thead><tr><th>c</th><th>d</th></tr></thead></table>
```

## Ordered list marker with leading zeros after a paragraph

Only a list that starts with 1 can interrupt a paragraph, and `01.` is a 1.
micromark asks for a single digit, a `1`.
GitHub reads a list, as we do.
The same goes for what a list item interrupts besides a paragraph, an open liquid tag.
`decided by: accident (the number is compared as text)`
`runner: none, no token has the shape`

~~~~markdown
a
01. b
~~~~

```html
<!-- micromark -->
<p>a
01. b</p>
<!-- GitHub, ours -->
<p>a</p>
<ol>
<li>b</li>
</ol>
```

## Footnote definition nested in another

A line indented for the outer definition alone belongs to the outer one.
micromark lets it continue the inner one too: with no whitespace left to read,
the inner indent check (`tokenizeIndent` in `micromark-extension-gfm-footnote`) finds the outer definition's 4-column token as its own.
GitHub reads it as we do.
`decided by: accident (a stale token passes the check)`
`runner: footnote definition in another`

~~~~markdown
[^1]: a

    [^2]: b

    c
~~~~

```html
<!-- micromark: c in the inner definition -->
<x-fn>a <x-fn>b c</x-fn></x-fn>
<!-- GitHub, ours -->
<x-fn>a <x-fn>b</x-fn> c</x-fn>
```

## Checkbox on the line after its marker

A list item can start with a blank line, and its paragraph, a checkbox included, on the next one.
micromark marks where the checkbox can be (`_gfmTasklistFirstContentOfListItem`) before it reads that line:
any more indent than the item needs hides the checkbox, and with none, where the item is over, the mark is on another paragraph, whose `[x]` is lost.
`decided by: accident (a flag's lifetime)`
`runner: checkbox on the line after its marker`

~~~~markdown
*
   [x] a

+
[x] b
~~~~

```html
<!-- mdast: a is no task, and the last paragraph is " b" -->
<ul><li>[x] a</li></ul>
<ul><li></li></ul>
<p> b</p>
<!-- GitHub, ours -->
<ul><li><input type="checkbox" checked=""> a</li></ul>
<ul><li></li></ul>
<p>[x] b</p>
```

## Blank lines next to a footnote definition make a list item loose

`mdast-util-from-markdown` decides whether an item is loose from its blank lines, and knows only the core containers.
A blank line inside a definition counts as the enclosing item's own
(so does the definition's first line when nothing follows the colon),
and one after the last item of a list inside a definition counts as inside that item.
GitHub keeps both lists tight, as we do.
`decided by: accident (the core package cannot know the extension's tokens)`
`runner: blank line by an item and a footnote definition`

~~~~markdown
- a
  [^1]: b

      c

[^2]: d
    - e

    1. f
~~~~

```html
<!-- mdast: a and e are loose -->
<ul>
<li>
<p>a</p>
<x-fn>b c</x-fn>
</li>
</ul>
<x-fn>d <ul><li><p>e</p></li></ul> <ol><li>f</li></ol></x-fn>
<!-- GitHub, ours: tight -->
<ul>
<li>a
<x-fn>b c</x-fn>
</li>
</ul>
<x-fn>d <ul><li>e</li></ul> <ol><li>f</li></ol></x-fn>
```

## Where a JavaScript expression ends

MDX asks acorn at each `}` whether the text so far is an expression; a lexer (`src/mdx/js.rs`) finds the `}` here.
So JavaScript that acorn rejects still gives a tree: MDX reports an error, and here the consumer that parses the code does.
A `/` or a `<` is an operand or an operator by what came before it, a `}` included, which the lexer works out without a grammar.
No valid expression is known to end elsewhere: not in 67,241 local `.js` / `.jsx` / `.mjs` files, each wrapped as one,
nor in millions of generated ones.
The exception is acorn's: it takes a class or a function after a ternary's `:` for a declaration,
and the regular expression below for one, where JavaScript has a division.
A tag's attributes have two rules on top that are the consumer's too: the expression in `b={}` cannot be empty,
and one without a name must be a spread (`{...c}`).
`decided by: cost; acorn's reading is an accident of its tokenizer`
`runner: none, the runner skips what acorn rejects, and no token has the other shape`

~~~~mdx
{() => { a ? b : class {}
/}/.test(c) }}
~~~~

```text
MDX:  one expression
ours: the expression ends at the `}` between the slashes, which JavaScript rejects as well
```

## Where an ESM block ends

MDX asks acorn at each blank line whether the lines so far are a module, and reads on when the error is at their end.
The same lexer answers that here: it reads on inside brackets, and where an operand, a body or a module's name is missing.
Two kinds of block end earlier than MDX's:

- A statement whose cut half is no JavaScript: a blank line before the `=` of a `const` or a pattern,
  after `async`, inside `import.meta` and `import()`, or after the name in `export * as 'a b' from 'c'`.
  The consumer that parses the code reports it.
- `export {a}` with an `a` that is not declared yet, which is an error at the end to acorn.
  The statements up to its declaration are blocks of their own here; only a `from` after the blank line is lost, to a paragraph.

No valid module is known to end later than MDX's, but for the ternary of the section above.
A statement that is no `import` or `export` is an error to MDX, and here the consumer's to report.
An indented directive takes its indent off the lines of MDX's code, be it in a template literal; the span here has the source's.
`decided by: cost; no such block in 16,934 real files`
`runner: none, no token has the shapes; the runner compares the source of ESM, not its value`

~~~~mdx
export {a}

from 'b'
~~~~

```text
MDX:  one block
ours: `export {a}`, and a paragraph
```

## Attributes of text and leaf directives

`:name{…}` and `::name{…}` are no construct of MDX: to it, the braces are an expression.
Some pipelines add the directives, and formatting the braces as JavaScript would change them (`{a="b"}` to `{(a = "b")}`).
So where they fit the grammar of a directive's attributes they are an `MdxDirectiveAttributes` node, verbatim.
What is no JavaScript is then no error.
The braces can also end before the expression does, and what is left of it is text, or an error where it has a `<` or a `{`.
`decided by: a formatter must not change what a directive reads`
`runner: none, the signature has the node as an expression, the runner skips what acorn rejects, and no token has a shape where the end differs`

~~~~mdx
:a{.b}

:a{b=/}/}
~~~~

```text
MDX:  a syntax error for the first; for the second, the expression `b=/}/`
ours: the attributes `{.b}`; the attributes `{b=/}`, and the text `/}`
```

## Names in JSX tags take any non-ASCII character

MDX asks for Unicode's `ID_Start` and `ID_Continue` in a tag's or attribute's name.
Here any non-ASCII character but whitespace will do.
So a name MDX rejects (`<²a>`) gives an element; no name it accepts is lost.
`decided by: cost (the tables); more is accepted, nothing is read differently`
`runner: none, no token has the shape`

~~~~mdx
<²a />
~~~~

```text
MDX:  a syntax error
ours: an element named `²a`
```

## Kept: quirks weighed and reproduced

Spec deviations we reproduce on purpose. Each was put through the same questions; none is an accident.

- **A complete type 7 tag on a lazy line interrupts the paragraph** (`> a\n<a>\n> c`: an HTML block inside the quote; cmark ≥ 0.30 reads paragraph text).
  Intent: `html-flow.js` lifts the restriction when `parser.lazy[line]`, and micromark's tests pin it.
- **A type 7 tag line outranks a table** (`a\n<a>\n:-:`: an HTML block, not a table with header `<a>`).
  Neither spec covers a delimiter row stealing the paragraph's last line; no evidence either way, so kept.
- **A `{%` / `{{` line interrupts a paragraph only as a complete flow tag** (`a\n{% x\nb`: one paragraph;
  `a\n{% x %}\nb`: paragraph, liquid, paragraph). Intent: prettier/prettier#20087 runs the whole construct in interrupt mode.
- **During table continuation a liquid opener is only a candidate** (`{% x` stays a row unless the tag completes).
  Intent: `_gfmTableDynamicInterruptHack` exists for exactly this.
- **A row that is only a `|` has an empty cell** (`|a|\n|-|\n|`; GitHub ends the table there and reads a paragraph).
  The GFM spec does not cover it, and Prettier prints the row; as a header it is no table for either.
- **Whitespace-only text after a task-list checkbox** (`- [x]   \n  :-:` is a table, not a task item).
  No deviation: the table construct runs before the task-list check, in cmark-gfm as well.

- **A multi-line expression that starts on a lazy line opens inside the container** (`- a\n{b\n  + c}`: in the item, while `- a\n{b}` is after the list).
  An accident like the type 7 tag's, but the MDX compilers build this tree; the other choice is an error.

## GFM spec suite: pinned cmark-gfm difference

The GFM suite's expectations come from cmark-gfm.
Where micromark differs, the failure stays pinned in `tasks/conformance/snapshots/gfm.snap`.

- Example 628: cmark-gfm recognizes `ftp://` autolink literals; micromark (and we) only `http` / `https` / `www.` / email.
- `<input>` attribute order differs too; the runner canonicalizes it.
