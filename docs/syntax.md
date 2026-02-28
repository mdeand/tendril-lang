# Syntax

Tendril documents consist of three syntactic modes: **text**, **directives**,
and **expressions**.  The lexer switches between these based on leading
characters.

## Text mode

Any line that does not start with `\` is plain text.  Consecutive text lines
are grouped into paragraphs.

```text
Lorem ipsum dolor sit amet, consectetur adipiscing elit.
Sed do eiusmod tempor incididunt ut labore.
```

The HTML backend wraps each text block in a `<p>` element.

## Directives

Lines beginning with `\key` (backslash + identifier, **no** parenthesis) set
page‑level metadata.  The key and value are separated by whitespace; the value
extends to the end of the line.

```text
\title My Page Title
\date 2026-03-01
\author Alice
\language en
```

Directives are stored in the DOM's `properties` map and surfaced in HTML as
`<title>`, `<meta>` tags, and `<html lang="…">`.

## Expressions

An expression is introduced by `\(` and uses S‑expression (Lisp) syntax.
Expressions can appear at block level (own line) or inline within text.

```text
\(heading 1 "Introduction")

This is \(bold "important") text with a \(link "https://example.com" "link").
```

### Atoms

| Kind    | Examples              | Notes                            |
|:------- |:--------------------- |:-------------------------------- |
| Integer | `42`, `-7`            | 64‑bit signed                    |
| Float   | `3.14`, `-0.5`        | 64‑bit IEEE 754                  |
| String  | `"hello world"`       | Double‑quoted, no escape chars   |
| Symbol  | `foo`, `my-var`       | Identifiers / interned strings   |
| Bool    | `true`, `false`       | Built‑in boolean literals        |
| Quoted  | `'(a b c)`, `'sym`    | Unevaluated data                 |

### Forms

```text
;; Function application
\(concat "Hello " "World")

;; Local bindings (let)
\(let ((x Int 10) (y Int 20)) (+ x y))

;; Conditionals
\(if (> x 0) "positive" "non-positive")

;; Definitions
\(define greeting "Salve!")
\(define double (n) (* n 2))

;; Type annotations (precede a define)
\(: double (-> Int Int))
\(define double (n) (* n 2))

;; Lambda (anonymous function)
\(lambda (x) (* x x))

;; Ascription (inline type check)
\(the Int (+ 1 2))
```

### DOM‑producing builtins

These return `Node` values that the HTML backend renders directly:

```text
\(heading 2 "Section Title")       ;; <h2>…</h2>
\(bold "text")                     ;; <strong>…</strong>
\(italic "text")                   ;; <em>…</em>
\(code "text")                     ;; <code>…</code>
\(link "url" "label")              ;; <a href="…">…</a>
\(image "url" "alt")               ;; <img src="…" alt="…">
\(list "a" "b" "c")                ;; <ul><li>…</li>…</ul>
\(include "path/to/file.txt")      ;; inline file contents
\(import "other.tns")              ;; import definitions
```

## File types

| Extension | Description                                             |
|---------- |:------------------------------------------------------- |
| `.tnd`    | Tendril page — text + directives + expressions → output |
| `.tns`    | Tendril definitions — `define`/`:` only, no output      |

Definition files (`.tns`) are evaluated for their bindings but produce no
rendered output.  They are useful for sharing functions and constants across
pages via `(import …)`.

## Comments

Comments are not yet implemented in the lexer.  Lines that are part of
expressions can use `;; …` as a convention, but this is currently not parsed.
