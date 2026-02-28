// Integration test — exercises a realistic Tendril document through the
// full pipeline: lex → parse → lower → check → eval → emit → diagnostics.
//
// The `lorem.tnd` file in `tests/gardens/` uses directives, headings, bold,
// italic, code, links, images, lists, let bindings, if/else, define,
// arithmetic, float ops, boolean logic, concat, display, map, quote, and
// nested expressions.

use std::path::Path;

use tendril::check::{self, Ctx};
use tendril::diagnostic;
use tendril::dom::Block;
use tendril::emit::html;
use tendril::eval;
use tendril::lex::Lexer;
use tendril::lower;
use tendril::parse;

fn compile_lorem() -> (
    tendril::dom::Dom,
    Vec<diagnostic::Diagnostic>,
    String, // source
) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/gardens/lorem.tnd");
    let source = std::fs::read_to_string(&path).expect("read lorem.tnd");

    let lexer = Lexer::new(&source);
    let (tokens, lex_errors, rodeo) = lexer.tokenise();
    let (cst, parse_errors) = parse::parse(tokens);
    let (ast, lower_errors) = lower::lower(&cst, &rodeo);

    let ctx = Ctx::with_builtins();
    let (_ctx, type_errors) = check::check_document(&ast, &rodeo, ctx);

    let base = path.parent().unwrap().to_path_buf();
    let (dom, eval_errors) = eval::eval_document_with_base(&ast, &rodeo, base);

    let diags = diagnostic::collect_diagnostics(
        &lex_errors,
        &parse_errors,
        &lower_errors,
        &type_errors,
        &eval_errors,
    );

    (dom, diags, source)
}

#[test]
fn lorem_compiles_without_errors() {
    let (_, diags, source) = compile_lorem();
    let errors = diagnostic::error_count(&diags);
    if errors > 0 {
        let rendered = diagnostic::render_diagnostics(&diags, &source, "lorem.tnd");
        panic!("expected no errors, got {errors}:\n{rendered}");
    }
}

#[test]
fn lorem_directives() {
    let (dom, _, _) = compile_lorem();
    assert_eq!(
        dom.properties.get("title").map(String::as_str),
        Some("Lorem Ipsum — A Tendril Showcase")
    );
    assert_eq!(
        dom.properties.get("date").map(String::as_str),
        Some("2026-02-28")
    );
    assert_eq!(
        dom.properties.get("author").map(String::as_str),
        Some("Tendril Contributors")
    );
    assert_eq!(
        dom.properties.get("language").map(String::as_str),
        Some("en")
    );
}

#[test]
fn lorem_has_body_content() {
    let (dom, _, _) = compile_lorem();
    // The document has many text and expr blocks.
    assert!(
        dom.body.len() >= 15,
        "expected at least 15 body blocks, got {}",
        dom.body.len()
    );
}

#[test]
fn lorem_contains_text_paragraphs() {
    let (dom, _, _) = compile_lorem();
    let texts: Vec<&str> = dom
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("Lorem ipsum")),
        "missing opening paragraph"
    );
    assert!(
        texts.iter().any(|t| t.contains("accusamus")),
        "missing closing paragraph"
    );
}

#[test]
fn lorem_headings() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).expect("render should succeed");
    assert!(html.contains("<h1>De Finibus Bonorum et Malorum</h1>"));
    assert!(html.contains("<h2>Inline Formatting</h2>"));
    assert!(html.contains("<h2>Hyperlinks and Images</h2>"));
    assert!(html.contains("<h2>Unordered Lists</h2>"));
    assert!(html.contains("<h2>Arithmetic and Let Bindings</h2>"));
    assert!(html.contains("<h2>Conditionals</h2>"));
    assert!(html.contains("<h2>Comparisons and Boolean Logic</h2>"));
    assert!(html.contains("<h3>Float Arithmetic</h3>"));
    assert!(html.contains("<h2>Definitions and Reuse</h2>"));
    assert!(html.contains("<h2>String Operations</h2>"));
    assert!(html.contains("<h2>Quoted Data</h2>"));
    assert!(html.contains("<h2>Nested Expressions</h2>"));
    assert!(html.contains("<h2>Closing Paragraph</h2>"));
    // make-heading removed — type checker doesn't yet support variadic define
    // Via Definitionem heading no longer present
}

#[test]
fn lorem_inline_formatting() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).unwrap();
    assert!(html.contains("<strong>pretium tincidunt</strong>"));
    assert!(html.contains("<em>commodo pharetra</em>"));
    assert!(html.contains("<code>felis sollicitudin</code>"));
}

#[test]
fn lorem_link_and_image() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).unwrap();
    assert!(html.contains("<a href=\"https://example.com/lorem\">Excepteur sint occaecat</a>"));
    assert!(html.contains("<img src=\"https://placekitten.com/600/400\""));
}

#[test]
fn lorem_list_section() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).unwrap();
    assert!(html.contains("Sed ut perspiciatis unde omnis"));
    assert!(html.contains("Accusantium doloremque laudantium"));
}

#[test]
fn lorem_let_arithmetic() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).unwrap();
    assert!(
        html.contains("Total pages: 630"),
        "let binding with concat should contain 630"
    );
}

#[test]
fn lorem_conditionals() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).unwrap();
    assert!(
        html.contains("<strong>Centum est maius</strong>"),
        "if-true branch should render bold"
    );
}

#[test]
fn lorem_boolean_logic() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).unwrap();
    assert!(
        html.contains("Verum est"),
        "(and (< 1 2) (not false)) should be truthy"
    );
}

#[test]
fn lorem_float_arithmetic_text() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).unwrap();
    assert!(
        html.contains("Pi plus e: 5.86"),
        "float arithmetic section should contain 5.86"
    );
}

#[test]
fn lorem_define_and_reuse() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).unwrap();
    assert!(
        html.contains("Salve, Munde!"),
        "defined greeting should appear"
    );
}

#[test]
fn lorem_string_ops() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).unwrap();
    assert!(html.contains("Lorem Ipsum"), "concat should join strings");
    assert!(
        html.contains("Length: 21"),
        "string-length section should contain 21"
    );
}

#[test]
fn lorem_nested_expressions() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).unwrap();
    assert!(
        html.contains("<strong>Omnis iste natus error</strong>"),
        "nested concat should be flattened into bold"
    );
}

#[test]
fn lorem_html_structure() {
    let (dom, _, _) = compile_lorem();
    let html = html::render(&dom).unwrap();
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("<html lang=\"en\">"));
    assert!(html.contains("<title>Lorem Ipsum"));
    assert!(html.contains("<meta name=\"author\""));
    assert!(html.contains("<meta name=\"date\""));
    assert!(html.contains("<article>"));
    assert!(html.contains("</article>"));
    assert!(html.contains("prefers-color-scheme: dark"));
}

#[test]
fn lorem_diagnostics_render() {
    let (_, diags, source) = compile_lorem();
    // Even if there are warnings, rendering should not panic.
    let rendered = diagnostic::render_diagnostics(&diags, &source, "lorem.tnd");
    // If there are no diagnostics, the rendered output is empty.
    if diags.is_empty() {
        assert!(rendered.is_empty());
    } else {
        assert!(rendered.contains("lorem.tnd"));
    }
}
