# Backends

A backend converts the evaluated DOM (document object model) of a Tendril
document into a specific output format.  Backends live under `src/emit/`.

## HTML (`src/emit/html.rs`)

The primary backend.  Produces a self‑contained HTML5 document with inline CSS
optimised for reading.

### Pipeline

```
Dom { properties, body } → <!DOCTYPE html> … </html>
```

1. **Properties → head:** `title` → `<title>`, `author` → `<meta name="author">`,
   `date` → `<meta name="date">`, `language` → `<html lang="…">`.
2. **Body blocks → article:** Each `Block::Text` becomes a `<p>`.  Each
   `Block::ExprValue` is rendered according to its `Value` variant.
3. **Node rendering:** DOM nodes map directly to HTML elements:

   | Node           | HTML output                          |
   |:-------------- |:------------------------------------ |
   | `Heading`      | `<h1>`–`<h6>`                        |
   | `Bold`         | `<strong>`                           |
   | `Italic`       | `<em>`                               |
   | `Code`         | `<code>`                             |
   | `Link`         | `<a href="…">…</a>`                 |
   | `Image`        | `<img src="…" alt="…" />`           |
   | `List`         | `<ul><li>…</li>…</ul>`              |
   | `Include`      | `<pre><code>…</code></pre>`         |
   | `Import`       | (no output — side‑effect only)      |

4. **CSS:** A built‑in stylesheet (`READING_CSS`) is inlined in the `<head>`.
   It provides:
   - Serif body text (Georgia / Times stack) at `1.15rem`, `1.8` line height
   - `65ch` max‑width for comfortable reading
   - Dark mode via `prefers-color-scheme: dark`
   - Styled code blocks, blockquotes, links, and images

### Definition files

Files with `FileKind::Definitions` (`.tns`) produce no output — `html::render`
returns `None`.

## Adding a new backend

1. Create `src/emit/my_format.rs`.
2. Implement a `render(dom: &Dom) -> Option<String>` function.
3. Re‑export the module from `src/emit/mod.rs` (or `src/emit.rs`).
4. Wire it into `serve::compile_file()` by matching the `build.backend`
   field in `Garden.toml`.

The `Dom` struct is backend‑agnostic — it contains `properties` (a
`HashMap<String, String>`) and a `body` (a `Vec<Block>`).  All rendering
decisions are made by the backend, not the evaluator.

## Future backends

Planned but not yet implemented:

- **Markdown** — emit CommonMark `.md` files
- **JSON** — structured export of the DOM for external tooling
- **Atom / RSS** — feed generation from collections
