# Designing a small build cache

A build cache answers one question: *has this exact work been done before?* If the answer is yes, the tool copies the previous result; if it is no, the tool does the work and remembers it. Everything else, from remote storage to eviction, is a refinement of that idea.

This guide walks through the design of a cache for a monorepo with a few hundred packages. It assumes you have read the [introduction](./introduction.md "Start here") and know what a **task graph** is.

## Choosing the key

The key must cover *every* input that can change the output. Missing one gives you a stale result, which is **much worse** than a slow build, because nobody trusts the cache again after the first wrong artifact.

1. The contents of the source files, not their modification times.
2. The command line, including flags that look harmless:
   - `--minify` and `--sourcemap` obviously change the output.
   - `--jobs` should not, but verify that before you leave it out.

   When in doubt, include the flag. An extra miss costs seconds.
3. The version of each tool, for example the output of `node --version`.
4. The environment variables that the task declares.

> A key that is too wide wastes time.
> A key that is too narrow wastes *trust*.
>
> > Prefer wasting time.

Hashing is rarely the bottleneck. Reading the files is, so read them once:

```rust
fn hash_inputs(paths: &[PathBuf]) -> io::Result<u64> {
    let mut hasher = DefaultHasher::new();
    for path in paths {
        // The path is part of the key: a rename can change the output.
        path.hash(&mut hasher);
        fs::read(path)?.hash(&mut hasher);
    }
    Ok(hasher.finish())
}
```

## Storing the result

Write to a temporary file first and rename it into place\. A rename is atomic on every file system we support, so a reader sees either the old entry or the new one, never half of it.  
The same trick works for the index.

The layout on disk is deliberately boring:

    .cache/
      index.json
      objects/
        3f/9a0c51
        a7/11de02

* `index.json` maps a key to a list of objects.
* `objects/` holds the files, named after their contents.
* Nothing else belongs here; see [the layout reference][layout] for the reasons.

![Diagram of a cache lookup](./images/lookup.svg "Lookup flow")

### Eviction

Least recently used is good enough. We tried __three__ smarter policies, and _none_ of them beat it by more than 2&nbsp;% on our own history. The numbers are in the [benchmark notes][notes], along with a script to reproduce them.

Sharing a cache between machines
--------------------------------

A remote cache is the same cache behind an HTTP server, with two new problems: *latency* and ***authentication***. Fetch in parallel, and never let a pull request from a fork write to it. The endpoint is a plain `PUT`:

~~~sh
curl --fail --upload-file "$object" \
  "https://cache.example.com/v1/objects/$hash"
~~~

Questions are welcome at <https://example.com/discussions>, or by mail to <cache@example.com>.

* * *

日本語や絵文字 🎉 を含むパスも、バイト列としてそのまま**ハッシュ**に渡します。Les chemins accentués, comme `été.txt`, suivent la même règle.

[layout]: ./reference/layout.md
[notes]: <./notes/benchmark results.md> 'Measured on our own CI'
