//! Structured Markdown (05 §16), exercised through the function library.

use super::*;

fn markdown(source: &str) -> Value {
    let mut env = FakeEnv::new().var("source", text(source));
    run_in(&mut env, "parse($source, markdown)").unwrap()
}

fn field<'a>(value: &'a Value, name: &str) -> &'a Value {
    let Value::Record(record) = value else { panic!("record: {value:?}") };
    record.get(name).unwrap()
}

fn items(value: &Value) -> &[Value] {
    let Value::List(items) = value else { panic!("list: {value:?}") };
    items
}

#[test]
fn markdown_quote_tabs_keep_their_source_columns() {
    let value = markdown(">\t\tfoo");
    let quote = &items(&value)[0];
    let code = &items(field(quote, "blocks"))[0];
    assert_eq!(field(code, "type"), &sym("code"));
    assert_eq!(field(code, "text"), &text("  foo"));
}

#[test]
fn markdown_preserves_structured_blocks() {
    let value = markdown(
        "# Title\n\nparagraph\ncontinued\n\n> quote\n\n3. first\n   - nested\n4. second\n\n```rust\nlet x = 1;\n```\n\n---\n",
    );
    let blocks = items(&value);
    assert_eq!(blocks.len(), 6);
    assert_eq!(field(&blocks[0], "type"), &sym("heading"));
    assert_eq!(field(&blocks[0], "level"), &num(1.0));
    assert_eq!(field(&blocks[0], "text"), &text("Title"));
    assert_eq!(field(&blocks[1], "text"), &text("paragraph continued"));
    assert_eq!(field(&blocks[2], "type"), &sym("quote"));
    assert_eq!(field(&items(field(&blocks[2], "blocks"))[0], "text"), &text("quote"));
    assert_eq!(field(&blocks[3], "type"), &sym("item-list"));
    assert_eq!(field(&blocks[3], "ordered"), &Value::Boolean(true));
    assert_eq!(field(&blocks[3], "start"), &num(3.0));
    let list_items = items(field(&blocks[3], "items"));
    assert_eq!(list_items.len(), 2);
    assert_eq!(field(&items(field(&list_items[0], "blocks"))[1], "type"), &sym("item-list"));
    assert_eq!(field(&blocks[4], "type"), &sym("code"));
    assert_eq!(field(&blocks[4], "language"), &text("rust"));
    assert_eq!(field(&blocks[4], "text"), &text("let x = 1;"));
    assert_eq!(field(&blocks[5], "type"), &sym("rule"));
}

#[test]
fn markdown_runs_use_graphemes_and_safe_link_schemes() {
    let value = markdown(
        "**é *🧑‍💻*** and `a  b` ~~old~~ [link](https://desen.dev) ![alt](tel:123) [bad](javascript:alert(1))",
    );
    let block = &items(&value)[0];
    assert_eq!(field(block, "text"), &text("é 🧑‍💻 and a  b old link alt bad"));
    let runs = items(field(block, "runs"));
    assert_eq!(runs.len(), 6);
    assert_eq!(field(&runs[0], "kind"), &sym("bold"));
    assert_eq!(field(&runs[0], "start"), &num(0.0));
    assert_eq!(field(&runs[0], "end"), &num(3.0));
    assert_eq!(field(&runs[1], "kind"), &sym("italic"));
    assert_eq!(field(&runs[1], "start"), &num(2.0));
    assert_eq!(field(&runs[1], "end"), &num(3.0));
    assert_eq!(field(&runs[4], "link"), &text("https://desen.dev"));
    assert_eq!(field(&runs[5], "link"), &text("tel:123"));
}

#[test]
fn markdown_split_graphemes_belong_to_the_first_code_point() {
    let value = markdown("*e*\u{0301}x e*\u{0301}*x");
    let block = &items(&value)[0];
    assert_eq!(field(block, "text"), &text("e\u{0301}x e\u{0301}x"));
    let runs = items(field(block, "runs"));
    assert_eq!(runs.len(), 1);
    assert_eq!(field(&runs[0], "kind"), &sym("italic"));
    assert_eq!(field(&runs[0], "start"), &num(0.0));
    assert_eq!(field(&runs[0], "end"), &num(1.0));
}

#[test]
fn markdown_references_entities_breaks_and_literal_html() {
    let value = markdown(
        "[*label*][REF] &copy; &#x1F600;  \nhard\nsoft <b>raw</b>\n\n[ref]: https://desen.dev \"title\"\n",
    );
    let block = &items(&value)[0];
    assert_eq!(items(&value).len(), 1);
    assert_eq!(field(block, "text"), &text("label © 😀\nhard soft <b>raw</b>"));
    assert_eq!(items(field(block, "runs")).len(), 2);
    assert_eq!(field(&items(field(block, "runs"))[0], "kind"), &sym("link"));
}

#[test]
fn markdown_gfm_tables_normalize_cells_and_keep_task_markers() {
    let value = markdown(
        "| left | right |\n| :--- | ---: |\n| **a** | b \\| c | extra |\n| only |\n\n- [ ] task\n\nwww.desen.dev and hello@example.org",
    );
    let blocks = items(&value);
    assert_eq!(field(&blocks[0], "type"), &sym("table"));
    assert_eq!(field(&blocks[0], "alignments"), &list(vec![sym("start"), sym("end")]));
    let rows = items(field(&blocks[0], "rows"));
    assert_eq!(rows.len(), 3);
    assert_eq!(items(&rows[1]).len(), 2);
    assert_eq!(field(&items(&rows[1])[1], "text"), &text("b | c"));
    assert_eq!(field(&items(&rows[2])[1], "text"), &text(""));
    let task = &items(field(&items(field(&blocks[1], "items"))[0], "blocks"))[0];
    assert_eq!(field(task, "text"), &text("[ ] task"));
    assert_eq!(items(field(&blocks[2], "runs")).len(), 2);
}

#[test]
fn markdown_leaf_boundaries_keep_code_and_html_literal() {
    let value = markdown(
        "A heading\n---\n\n    a\n    b\n\n<div>\n**literal** &amp;\n</div>\n\n> ```\n> code\noutside\n\n- ```\n  content\noutside again",
    );
    let blocks = items(&value);
    assert_eq!(field(&blocks[0], "type"), &sym("heading"));
    assert_eq!(field(&blocks[1], "text"), &text("a\nb"));
    assert_eq!(field(&blocks[2], "text"), &text("<div>\n**literal** &amp;\n</div>"));
    assert_eq!(items(field(&blocks[2], "runs")).len(), 0);
    assert_eq!(field(&blocks[3], "type"), &sym("quote"));
    assert_eq!(field(&blocks[4], "text"), &text("outside"));
    assert_eq!(field(&blocks[5], "type"), &sym("item-list"));
    assert_eq!(field(&blocks[6], "text"), &text("outside again"));
}

#[test]
fn markdown_reference_matching_uses_full_unicode_case_folding() {
    let value = markdown(
        "[ẞ] [second][ss] [third][]\n\n[SS]: HTTPS://first.dev\n[ss]: https://ignored.dev\n[third]: <https://third.dev?q=a&amp;b>\n",
    );
    let block = &items(&value)[0];
    assert_eq!(field(block, "text"), &text("ẞ second third"));
    let runs = items(field(block, "runs"));
    assert_eq!(runs.len(), 3);
    assert_eq!(field(&runs[0], "link"), &text("HTTPS://first.dev"));
    assert_eq!(field(&runs[1], "link"), &text("HTTPS://first.dev"));
    assert_eq!(field(&runs[2], "link"), &text("https://third.dev?q=a&b"));
}

#[test]
fn markdown_delimiters_obey_flanking_and_the_rule_of_three() {
    let value = markdown(
        "within_word_text a***b***c *one**two* **three *four* five** ~six~ ~~~seven~~~ \\*literal\\*",
    );
    let block = &items(&value)[0];
    assert_eq!(
        field(block, "text"),
        &text("within_word_text abc one**two three four five six ~~~seven~~~ *literal*")
    );
    let kinds: Vec<&Value> = items(field(block, "runs")).iter().map(|run| field(run, "kind")).collect();
    assert_eq!(
        kinds,
        vec![
            &sym("italic"),
            &sym("bold"),
            &sym("italic"),
            &sym("bold"),
            &sym("italic"),
            &sym("strikethrough")
        ]
    );
}

#[test]
fn markdown_container_nesting_uses_runtime_value_limit() {
    let mut env = FakeEnv::new().var("source", text(&format!("{}content", "> ".repeat(129))));
    assert_eq!(run_in(&mut env, "parse($source, markdown)").unwrap_err().code, "R7008");
}

#[test]
fn markdown_link_grouping_precedes_extended_autolinks() {
    let value =
        markdown("[a https://b.dev](https://a.dev) [www.x.dev](https://a.dev) [a <https://b.dev>](/outer)");
    let block = &items(&value)[0];
    assert_eq!(field(block, "text"), &text("a https://b.dev www.x.dev [a https://b.dev](/outer)"));
    let runs = items(field(block, "runs"));
    assert_eq!(runs.len(), 3);
    assert_eq!(field(&runs[0], "link"), &text("https://a.dev"));
    assert_eq!(field(&runs[1], "link"), &text("https://a.dev"));
    assert_eq!(field(&runs[2], "link"), &text("https://b.dev"));
    let malformed = "[x](".repeat(4000);
    assert_eq!(field(&items(&markdown(&malformed))[0], "text"), &text(&malformed));
}

#[test]
fn markdown_empty_entity_tail_stays_in_the_extended_autolink() {
    let url = "https://x.dev/&;";
    let value = markdown(url);
    let block = &items(&value)[0];
    assert_eq!(field(block, "text"), &text(url));
    let runs = items(field(block, "runs"));
    assert_eq!(runs.len(), 1);
    assert_eq!(field(&runs[0], "link"), &text(url));
    assert_eq!(field(&runs[0], "end"), &num(url.len() as f64));
}

#[test]
fn markdown_pinned_html_and_gfm_edges_follow_the_primary_specs() {
    let value = markdown(
        "foo <!-- this is a --\ncomment - with *hyphens* -->\n\nfoo <!--> *after* <!---> **end**\n\nfoo <!a*b> *after*\n\n| A | B |\n| -- | -- |\nbody without pipes\n\nmailto:a@x.dev/ !www.x.dev ~single~ ~~~literal~~~ a@.dev a@x..dev\n\n<script/>\n*parsed*",
    );
    let blocks = items(&value);
    assert_eq!(field(&blocks[0], "text"), &text("foo <!-- this is a --\ncomment - with *hyphens* -->"));
    assert!(items(field(&blocks[0], "runs")).is_empty());
    assert_eq!(items(field(&blocks[1], "runs")).len(), 2);
    assert_eq!(field(&blocks[2], "text"), &text("foo <!a*b> after"));
    assert_eq!(items(field(&blocks[2], "runs")).len(), 1);
    let rows = items(field(&blocks[3], "rows"));
    assert_eq!(rows.len(), 2);
    assert_eq!(field(&items(&rows[1])[0], "text"), &text("body without pipes"));
    let runs = items(field(&blocks[4], "runs"));
    assert_eq!(runs.len(), 2);
    assert_eq!(field(&runs[0], "start"), &num(0.0));
    assert_eq!(field(&runs[0], "end"), &num(14.0));
    assert_eq!(field(&runs[1], "kind"), &sym("strikethrough"));
    assert_eq!(field(&blocks[5], "text"), &text("<script/> parsed"));
    assert_eq!(items(field(&blocks[5], "runs")).len(), 1);
}

#[test]
fn markdown_lazy_container_lines_remain_paragraph_continuations() {
    let value = markdown("> foo\nbar\n===\n\n- foo\nbar\n===\n\n> heading\n> ===");
    let blocks = items(&value);
    let quote = &items(field(&blocks[0], "blocks"))[0];
    assert_eq!(field(quote, "type"), &sym("paragraph"));
    assert_eq!(field(quote, "text"), &text("foo bar ==="));
    let list_item = &items(field(&blocks[1], "items"))[0];
    let paragraph = &items(field(list_item, "blocks"))[0];
    assert_eq!(field(paragraph, "type"), &sym("paragraph"));
    assert_eq!(field(paragraph, "text"), &text("foo bar ==="));
    assert_eq!(field(&items(field(&blocks[2], "blocks"))[0], "type"), &sym("heading"));
}
