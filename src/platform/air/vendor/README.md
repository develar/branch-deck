# Vendored Air HTML Kit

This directory holds byte-for-byte copies of `html-kit.js` and its direct dependency `ide-style-variables.js` from
`ultimate` (`plugins/air/native/air-apps/host-page/`).

## Temporary workflow

`html-kit.js` will soon be extracted from `ultimate` into its own standalone package to make consuming and updating it
easier. Until that package ships, update these copies periodically with:

```bash
pnpm sync:html-kit
```

Pass `--from <path>` or set `ULTIMATE_DIR` when `ultimate` is not a sibling directory. Verify that the copies match an
`ultimate` checkout without writing files:

```bash
pnpm sync:html-kit -- --check
```

Do not edit the copied `.js` files here by hand; Oxfmt and Oxlint ignore them so they stay byte-for-byte identical to
`ultimate`.
