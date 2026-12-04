//! Front matter as properties: what a knowledge base's YAML actually looks
//! like, what the interface may show, and what it must refuse to touch.
//! Every test here is about bytes: a value read as written, an edit that
//! changes one line, a shape we cannot model reported instead of guessed.

use fdl_core::frontmatter::{FrontMatter, Value, parse, set, set_or_add};

/// The shapes `skills/kb-bootstrap/assets/templates/entry-skeleton.md` uses:
/// aligned inline `#` notes after empty values, after scalars, after lists.
const TEMPLATE: &str = "---\n# ===== 必填 =====\nid:                       # kebab-case，与文件名一致\nstatus: draft             # draft|verified|stale\nappCode: \"\"               # billingweb|supportweb\ntags: []                  # 分类标签\ncode_refs:                # 实际代码路径\n  - workspaces/...\n---\n";

const SAMPLE: &str = "---\nid: rule-a\ntitle: 规则 A\ntype: rule\nstatus: verified\nrelated_to:\n  - rule-b\n  - ghost\n---\nbody\n";

fn props(front: &str) -> FrontMatter {
    parse(front)
}

fn keys(fm: &FrontMatter) -> Vec<&str> {
    fm.props.iter().map(|p| p.key.as_str()).collect()
}

#[test]
fn keys_keep_their_order_and_values_stay_verbatim() {
    let fm = props(SAMPLE);
    assert!(!fm.malformed);
    assert_eq!(keys(&fm), ["id", "title", "type", "status", "related_to"]);
    assert_eq!(fm.props[1].value, Value::Text("规则 A".into()));
    assert_eq!(fm.props[4].value, Value::List(vec!["rule-b".into(), "ghost".into()]));
    // Lines are where the file has them: `related_to` runs to the closing fence.
    assert_eq!((fm.props[4].start, fm.props[4].end), (5, 8));
}

#[test]
fn a_quoted_value_stays_quoted() {
    let fm = props("---\ntitle: \"A: B\"\n---\n");
    assert_eq!(fm.props[0].value, Value::Text("\"A: B\"".into()));
}

#[test]
fn an_inline_list_is_inline() {
    let fm = props("---\ntags: [alpha, beta]\n---\n");
    assert_eq!(fm.props[0].value, Value::Inline(vec!["alpha".into(), "beta".into()]));
}

#[test]
fn a_folded_block_keeps_its_indicator() {
    let fm = props("---\ndescription: >\n  line one\n  line two\n---\n");
    let Value::Block { indicator, rows } = &fm.props[0].value else { panic!("{:?}", fm.props[0].value) };
    assert_eq!(indicator, ">");
    assert_eq!(rows, &["line one".to_string(), "line two".to_string()]);
}

#[test]
fn a_note_after_a_value_is_not_part_of_it() {
    let fm = props(TEMPLATE);
    assert_eq!(keys(&fm), ["id", "status", "appCode", "tags", "code_refs"]);
    assert_eq!(fm.props[0].value, Value::Text(String::new()));
    assert_eq!(fm.props[1].value, Value::Text("draft".into()));
    assert_eq!(fm.props[0].tail, "                       # kebab-case，与文件名一致");
    assert_eq!(fm.props[1].tail, "             # draft|verified|stale");
}

#[test]
fn comments_and_blank_lines_are_not_properties() {
    let fm = props("---\n# what this is\n\nid: rule-a\n\n# trailing\n---\n");
    assert_eq!(keys(&fm), ["id"]);
    assert!(!fm.malformed);
}

#[test]
fn duplicate_keys_both_stay() {
    let fm = props("---\nstatus: draft\nstatus: verified\n---\n");
    assert_eq!(keys(&fm), ["status", "status"]);
    assert_eq!(fm.props[0].value, Value::Text("draft".into()));
    assert_eq!(fm.props[1].value, Value::Text("verified".into()));
}

#[test]
fn a_tab_indent_is_malformed() {
    let fm = props("---\nid: rule-a\n\tstatus: draft\n---\n");
    assert!(fm.malformed);
}

#[test]
fn a_line_without_a_colon_is_malformed() {
    let fm = props("---\nid: rule-a\njust words\n---\n");
    assert!(fm.malformed);
}

#[test]
fn an_unclosed_fence_is_malformed() {
    let fm = props("---\nid: rule-a\n");
    assert!(fm.malformed);
    assert!(fm.props.is_empty());
}

#[test]
fn no_front_matter_is_empty_not_malformed() {
    let fm = props("");
    assert!(!fm.malformed);
    assert!(fm.props.is_empty());
}

#[test]
fn a_plain_scalar_continued_on_the_next_line_is_malformed() {
    let fm = props("---\ntitle: a long\ntitle continued\n---\n");
    assert!(fm.malformed);
}

#[test]
fn setting_a_scalar_changes_only_that_line() {
    let front = "---\nid: rule-a\nstatus: draft\n---\n";
    let out = set(front, "status", &Value::Text("verified".into())).unwrap();
    assert_eq!(out, "---\nid: rule-a\nstatus: verified\n---\n");
    let before: Vec<_> = front.lines().collect();
    let after: Vec<_> = out.lines().collect();
    let changed: Vec<_> = before.iter().zip(after.iter()).filter(|(a, b)| a != b).collect();
    assert_eq!(changed.len(), 1);
}

#[test]
fn setting_a_scalar_keeps_the_note_and_its_spacing() {
    let out = set(TEMPLATE, "status", &Value::Text("verified".into())).unwrap();
    assert!(out.contains("\nstatus: verified             # draft|verified|stale\n"), "{out}");
}

#[test]
fn setting_a_value_that_was_already_there_changes_nothing() {
    for front in [SAMPLE, TEMPLATE] {
        let fm = parse(front);
        for p in &fm.props {
            assert_eq!(set(front, &p.key, &p.value).as_deref(), Some(front), "{}", p.key);
        }
    }
}

#[test]
fn a_folded_block_keeps_its_indicator_and_indent() {
    let front = "---\ndescription: >\n  line one\n  line two\n---\n";
    let value = Value::Block { indicator: ">".into(), rows: vec!["line one".into(), "line two".into()] };
    assert_eq!(set(front, "description", &value).unwrap(), front);
}

#[test]
fn a_value_needing_quotes_gets_them() {
    let front = "---\ntitle: plain\n---\n";
    let out = set(front, "title", &Value::Text("A: B".into())).unwrap();
    assert_eq!(out, "---\ntitle: \"A: B\"\n---\n");
}

#[test]
fn setting_a_list_keeps_the_rest_of_the_file_and_its_indent() {
    let out = set(SAMPLE, "related_to", &Value::List(vec!["rule-c".into()])).unwrap();
    assert_eq!(
        out,
        "---\nid: rule-a\ntitle: 规则 A\ntype: rule\nstatus: verified\nrelated_to:\n  - rule-c\n---\nbody\n"
    );
}

#[test]
fn a_missing_key_is_added_before_the_closing_fence() {
    let front = "---\nid: rule-a\nstatus: draft\n---\n";
    let out = set_or_add(front, "related_to", &Value::List(vec!["rule-b".into()])).unwrap();
    assert_eq!(out, "---\nid: rule-a\nstatus: draft\nrelated_to:\n  - rule-b\n---\n");
    let fm = parse(&out);
    assert_eq!(fm.props.last().map(|p| p.key.as_str()), Some("related_to"));
    assert_eq!(fm.props.last().unwrap().value, Value::List(vec!["rule-b".into()]));
}

#[test]
fn adding_to_an_empty_block_works() {
    let out = set_or_add("---\n---\n", "status", &Value::Text("draft".into())).unwrap();
    assert_eq!(out, "---\nstatus: draft\n---\n");
}

#[test]
fn adding_needs_front_matter_to_add_to() {
    assert!(set_or_add("", "status", &Value::Text("draft".into())).is_none());
    assert!(set_or_add("# body only\n", "status", &Value::Text("draft".into())).is_none());
}

#[test]
fn setting_a_missing_key_is_refused() {
    assert!(set(SAMPLE, "appCode", &Value::Text("billingweb".into())).is_none());
}

#[test]
fn an_empty_scalar_keeps_its_colon_and_note() {
    let out = set(TEMPLATE, "appCode", &Value::Text(String::new())).unwrap();
    assert!(out.contains("\nappCode:               # billingweb|supportweb\n"), "{out}");
}

/// Every shape the module claims to read: reading it and writing the same
/// value back must leave the front matter byte for byte as it was.
#[test]
fn reading_then_writing_the_same_value_is_byte_identical() {
    let samples = [
        "---\nid: rule-a\n---\n",
        "---\nid: rule-a\ntitle: 规则 A\n---\n",
        "---\ntitle: \"A: B\"\n---\r\n",
        "---\ntags: [alpha, beta]\n---\n",
        "---\ntags: []                # nothing yet\n---\n",
        "---\nrelated_to:\n  - rule-b\n---\n",
        "---\nrelated_to:\n    - rule-b\n    - rule-c\n---\n",
        "---\ndescription: >\n  line one\n---\n",
        "---\ndescription: |\n  line one\n---\n",
        "---\nid: rule-a\n\n# comment\n---\n",
        TEMPLATE,
    ];
    for front in samples {
        let fm = parse(front);
        assert!(!fm.malformed, "{front:?}");
        for p in &fm.props {
            let out = set(front, &p.key, &p.value).unwrap_or_default();
            assert_eq!(out, front, "property {} of {front:?}", p.key);
        }
    }
}
