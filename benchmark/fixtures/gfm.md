<div align="center">
  <img src="./logo.svg" alt="Logo" width="120">
  <h1>example-toolkit</h1>
</div>

[![CI](https://github.com/example/toolkit/actions/workflows/ci.yml/badge.svg)](https://github.com/example/toolkit/actions) [![npm](https://img.shields.io/npm/v/example-toolkit)](https://www.npmjs.com/package/example-toolkit) ![license](https://img.shields.io/badge/license-MIT-blue)

> [!NOTE]
> Version 2 is a rewrite. See https://example.com/migrate for the guide,
> or stay on `1.x`, which gets fixes until June.

## Options

| Option | Type | Default | Description |
| :-- | :-: | --: | --- |
| `entry` | `string[]` | `["src/index.ts"]` | Files to start from, **relative** to `root` |
| `format` | `"esm" \| "cjs"` | `"esm"` | Output format; ~~`"umd"`~~ was removed in [v2](https://example.com/v2) |
| `minify` | `boolean` | `false` | Shorten the output, see [below](#minify)[^minify] |
| `target` | `string` | `"es2022"` | Any value of <kbd>target</kbd> in `tsconfig.json` |
| `watch` | `boolean` | `false` | Rebuild on change |

## Benchmarks

Package | Files | Cold | Warm
--- | ---: | ---: | ---:
small | 12 | 41 ms | 6 ms
medium | 840 | 310 ms | 22 ms
large | 12,400 | 2.9 s | 180 ms

The speedup is the ratio of the two, $$s = t_{cold} / t_{warm}$$, and the total cost over $$n$$ builds is:

$$
T(n) = t_{cold} + (n - 1) \cdot t_{warm}
$$

## Roadmap

- [x] Watch mode (#120, thanks to @someone)
- [x] Source maps
  - [x] Inline
  - [ ] External, with `sourcesContent` left out
- [ ] ~~Plugin API~~ moved to [example/plugins](https://github.com/example/plugins)
- [ ] Windows on ARM

<details>
<summary>What about <code>node_modules</code>?</summary>

They are external by default. Pass `--bundle-deps` to include them:

```sh
npx example-toolkit build --bundle-deps
```

</details>

## Support

Ask at www.example.com/chat or write to help@example.com. Report a vulnerability in private[^security], please<!-- not in an issue -->.

{% include "sponsors.md" %}

See also [[Troubleshooting]] and {{ site.docs_url }}.

::: tip
Run `example-toolkit doctor` first: it finds *most* setup problems.
:::

[^minify]: Names are kept when `keepNames` is set.
[^security]: The address is in [SECURITY.md](./SECURITY.md).

    We answer within two working days.
