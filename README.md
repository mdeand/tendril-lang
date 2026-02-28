# Tendril

> [!IMPORTANT]
> Tendril has not yet stablized and is subject to significant changes. Use at your own risk.

A declarative, Lisp‑flavoured document language for building digital gardens.
Write structured prose with S‑expression forms, optional types, and a built‑in
compilation pipeline that emits standalone HTML.

## Learn More

* [Core Docs](docs/index.md)

## Quick start

```bash
cargo install --path .
```

Create a starter garden directory with a `Garden.toml` (see
[examples/lorem-garden/Garden.toml](examples/lorem-garden/Garden.toml) for a full example):

```toml
[garden]
name = "my-garden"

[paths]
source = "."
output = "_site"
```

```text
\title Hello World
\date 2026-01-01
\author Alice

Welcome to my garden.

\(heading 1 "Greetings")

This is \(bold "bold"), \(italic "italic"), and \(code "code").

\(link "https://example.com" "A link")

\(let ((n Int 6)) (concat "2 × 3 = " (display (* 2 3))))
```

```bash
tendril build              # compile to _site/
tendril serve              # dev server on http://localhost:3000
tendril serve --port 8080  # custom port
```

# License

Licensed under MIT.