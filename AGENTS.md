# Tendril development guidelines

This document combines general coding conventions with information about the
"agents"—human or machine—that interact with the Tendril language and toolchain.
The aim is to keep the codebase maintainable, to make automated helpers predictable,
and to provide a reference for contributors.

## Rust coding guidelines

* Prioritise correctness and clarity. Optimise only when necessary and after
  measuring.
* Avoid unnecessary comments; explain *why* something is done if it's non‑obvious.
* Extend existing modules when possible; only create a new file for a distinct
  logical component. Prefer `src/foo.rs` over `src/foo/mod.rs`.
* Use `?` to propagate errors instead of `unwrap()` or panicking operations.
  Handle fallible operations explicitly rather than discarding them silently.
* Be cautious with indexing, casts, and other operations that can panic.
* When writing async code, ensure errors bubble up to the caller so they can be
  surfaced or logged. Use `anyhow::Result` or similar pervasive error types.
* Use descriptive names; avoid single‑letter variables unless in very local scopes.
* Shadow variables in async contexts to limit borrow scopes:
  ```rust
  executor.spawn({
      let task_ran = task_ran.clone();
      async move {
          *task_ran.borrow_mut() = true;
      }
  });
  ```
* When creating new crates, specify the library root explicitly in
  `Cargo.toml` (`[lib] path = "tendril.rs"`) rather than relying on `lib.rs`.
* Run `cargo clippy` (or the project's `./script/clippy`) before submitting
  patches.

These guidelines are deliberately terse; common sense and teamwork are expected.

## Agent roles

The term “agent” is used broadly.  Examples include:

| Agent type         | Responsibilities |
|-------------------|------------------|
| **Author**        | Write and maintain garden documents using Tendril syntax. Produce
|                   | examples, tests, and templates. |
| **Compiler / Backend** | Parse Tendril files, perform type checking, and generate output
|                   | (HTML, Markdown, etc.). Must emit clear diagnostics and support
|                   | plugins. |
| **Analyzer**      | Static analysis or formatting tools operating on Tendril ASTs.
|                   | Can enforce style, check links, or produce metadata. |
| **Assistant**     | AI-based or scripted helpers that suggest content, convert
|                   | between formats, or answer questions about the language. |

Agents may be CLI programs, editor plugins, or services running in CI.

## AI assistant guidelines

When building or interacting with an LLM or other automated assistant:

1. **Stick to the syntax.** Tendril is an s-expression language; output valid
   forms. If unsure, emit a bare `(page)`.
2. **Use types.** `:type` annotations improve clarity and enable compile-time
   checks.  Encourage their use in generated snippets.
3. **Focus on intent.** Describe *what* the document represents rather than how
   it will render in HTML.
4. **Surface errors.** Parse compiler diagnostics and present them in
   human-readable form.
5. **Provide conversion helpers.** Tasks like Markdown→Tendril or inserting link
   forms should yield idiomatic output.
6. **Handle metadata.** Automate generation/normalization of fields like tags,
   dates, and authors.

> _Example prompt:_ “You are a Tendril assistant. Given a description and a list
> of metadata fields, output a valid Tendril `(page …)` form. Use `:type`
> annotations and provide no prose.”

## Writing custom agents

* Use the `tendril::parser` and `tendril::ast` crates to read and manipulate
  documents programmatically.
* Invoke the type checker in `tendril::check` for validation.
* If a formatter exists (`tendril fmt`), run it on generated code before
  committing changes.
* Design CLI agents to support `--lint`/`--fix` modes for CI automation.

## Data sources

Agents needing corpus context can read `tests/gardens/` or other repository
notes. The type system itself is also a useful source of truth about form
fields and allowed values.

## Project-specific notes

* Keep sensitive configuration or API keys out of version control.
* Document significant agent behavior inline or in `docs/agents/` when complex.

---

With clear guidelines and well-defined roles, contributors can extend Tendril’s
tooling and scale the ecosystem without sacrificing quality.