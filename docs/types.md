# Type system

Tendril has an optional bidirectional type checker.  Types are checked at
compile time to catch mismatched arguments, missing bindings, and structural
errors before output is generated.

## Type annotations

Use `\(:` to annotate the next binding:

```text
\(: x Int)
\(define x 42)

\(: greet (-> Str Str))
\(define greet (name) (concat "Hello " name))
```

The checker verifies that the right‑hand side of the `define` matches the
declared type.  If no annotation is provided, `define` still works — the
binding is accepted but not type‑checked beyond its immediate use.

## Available types

| Type           | Description                            | Literal examples       |
|:-------------- |:-------------------------------------- |:---------------------- |
| `Int`          | 64‑bit signed integer                  | `42`, `-7`             |
| `Float`        | 64‑bit IEEE 754 float                  | `3.14`, `-0.5`         |
| `Str`          | UTF‑8 string                           | `"hello"`              |
| `Bool`         | Boolean                                | `true`, `false`        |
| `Symbol`       | Interned identifier                    | `foo`, `bar-baz`       |
| `Quoted`       | Unevaluated quoted data                | `'(a b c)`             |
| `Node`         | DOM node (heading, link, bold, …)      | result of `(bold "x")` |
| `(List T)`     | Homogeneous list of `T`                | —                      |
| `(-> P₁ … R)`  | Function from params to return type   | `(-> Int Int)`         |
| `Error`        | Poison type emitted after a type error | —                      |

## Type checking modes

### Synthesise (`synth`)

The checker infers a type from the expression:

- Integer literals → `Int`
- Float literals → `Float`
- String literals → `Str`
- `true`/`false` → `Bool`
- Quoted forms → `Quoted`
- Variable lookup → whatever type is bound in the context
- Function application → the return type of the callee

### Check (`check`)

The checker verifies that an expression has a given expected type.  This is
used for:

- `let` binding bodies (checked against the declared type)
- `define` bodies (checked against the preceding `:` annotation)
- `if` branches (both branches must agree)
- Function arguments (checked against parameter types)

## Built‑in function signatures

All standard builtins are pre‑registered in the typing context:

```text
+  -  *  /  mod       : (-> Int Int Int)
+. -. *. /.           : (-> Float Float Float)
<  >  <=  >=  =  !=   : (-> Int Int Bool)
and  or               : (-> Bool Bool Bool)
not                   : (-> Bool Bool)
concat                : (-> Str Str Str)
string-length         : (-> Str Int)
display               : (-> Str Str)    ;; eval accepts any type; checker is narrower
symbol->string        : (-> Symbol Str)
string->symbol        : (-> Str Symbol)
bold  italic  code    : (-> Str Node)
heading               : (-> Int Str Node)
link  image           : (-> Str Str Node)
include  import       : (-> Str Node)
```

> **Note:** The type checker is stricter than the evaluator in some cases.
> `display` at runtime converts any value to a string, but the checker
> currently types it as `Str → Str`.  `list`, `map`, and `filter` are
> available at runtime but not yet registered in the type checker.

## Error propagation

When a type error is detected, the checker emits a `TypeError` diagnostic and
substitutes `Ty::Error` for the offending sub‑expression.  `Ty::Error`
unifies with anything, preventing cascading errors from a single mistake.
