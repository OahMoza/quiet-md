//! 属性: the document's front matter as an area under the last block, closed
//! to one line until it is opened. A value can be edited in place — an entry's
//! head is what a knowledge base is read by, so it is written where it is read.
//! The text comes from the workspace (`Editor::set_props`) and is parsed by
//! `fdl_core::frontmatter`, which also says when it cannot model the block —
//! then the area shows it raw and does not offer to edit it.
//!
//! Editing here never writes a file: the row emits `EditorEvent::SetProperty`
//! and the window writes the front matter with `fdl_core::frontmatter::set`,
//! which changes that property's lines and nothing else.

use fdl_core::frontmatter::{FrontMatter, Value};

use super::view::{Editor, EditorEvent};
use crate::design::color;
use crate::editor_theme::Theme;
use crate::editor_ui::{icon, ui_text};
use crate::input::{TextField, TextFieldEvent};
use gpui::{prelude::FluentBuilder, *};

/// How much of a block we could not parse is shown: enough to recognise it.
const RAW_LINES: usize = 24;

/// The values 状态 takes in a knowledge base (schema driven, but 宽松: any text
/// the file already holds is shown as it is).
const STATUSES: [&str; 4] = ["draft", "verified", "stale", "archived"];

/// One property being typed into: its key, the input, and what listens to it.
struct Edit {
    key: String,
    field: Entity<TextField>,
    _sub: Subscription,
    /// The typed text is one more `related_to` target, not the property's whole value.
    append: bool,
}

/// What the area shows. `doc` is None for a file without front matter.
#[derive(Default)]
pub(crate) struct Props {
    pub(super) front: String,
    pub(super) doc: Option<FrontMatter>,
    pub(super) open: bool,
    edit: Option<Edit>,
    /// The property whose 状态 choices are showing.
    picking: Option<String>,
    /// An entry just mentioned in the body: offered as a `related_to`, not written
    /// behind the author's back.
    suggest: Option<String>,
}

impl Editor {
    /// Hand the open document its front matter text.
    pub fn set_props(&mut self, front: &str, cx: &mut Context<Self>) {
        if front == self.props.front {
            return;
        }
        self.props.front = front.to_string();
        self.props.doc = if front.trim().is_empty() {
            None
        } else {
            Some(fdl_core::frontmatter::parse(front))
        };
        // An empty block has nothing to open; a changed one ends any edit.
        if self.props.doc.as_ref().is_some_and(|d| d.props.is_empty()) {
            self.props.open = false;
        }
        self.props.edit = None;
        self.props.picking = None;
        self.props.suggest = None;
        cx.notify();
    }

    /// The area's state, for the last row's key in `sync_items`.
    pub(super) fn props_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = rustc_hash::FxHasher::default();
        let editing = self.props.edit.as_ref().map(|e| e.key.as_str());
        (self.props.front.as_str(), self.props.open, editing, self.props.picking.as_deref(), self.props.suggest.as_deref()).hash(&mut h);
        h.finish() | 1
    }

    /// The `related_to` targets the file declares, and whether it writes them inline.
    fn relation_items(&self) -> (Vec<String>, bool) {
        let Some(doc) = &self.props.doc else { return (Vec::new(), false) };
        for p in &doc.props {
            if p.key != "related_to" {
                continue;
            }
            match &p.value {
                Value::Inline(items) => return (items.clone(), true),
                Value::List(items) => return (items.clone(), false),
                Value::Text(t) if !t.is_empty() => return (vec![t.clone()], false),
                _ => return (Vec::new(), false),
            }
        }
        (Vec::new(), false)
    }

    /// A body mention of an entry just happened: offer it, do not write it.
    pub(super) fn suggest_relation(&mut self, kb_id: &str, cx: &mut Context<Self>) {
        let (items, _) = self.relation_items();
        if kb_id.is_empty() || items.iter().any(|t| t == kb_id) {
            return;
        }
        self.props.suggest = Some(kb_id.to_string());
        cx.notify();
    }

    fn set_relation(&mut self, items: Vec<String>, inline: bool, cx: &mut Context<Self>) {
        let value = if inline { Value::Inline(items) } else { Value::List(items) };
        cx.emit(EditorEvent::SetProperty("related_to".to_string(), value));
        self.props.suggest = None;
        cx.notify();
    }

    fn begin_edit(&mut self, key: String, text: String, append: bool, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| {
            let mut t = TextField::new(String::new(), cx);
            t.size = 13.;
            t.line_height = 20.;
            t.set_text(&text, cx);
            t
        });
        let _sub = cx.subscribe_in(&field, window, |this, _f, ev: &TextFieldEvent, window, cx| match ev {
            TextFieldEvent::Submit => this.commit_edit(cx),
            TextFieldEvent::Cancel => {
                this.props.edit = None;
                cx.notify();
                window.focus(&this.focus, cx);
            }
            _ => cx.notify(),
        });
        self.props.edit = Some(Edit { key, field, _sub, append });
        self.props.picking = None;
        // The field is the caret now: typing goes into it, not into the page.
        if let Some(edit) = self.props.edit.as_ref() {
            window.focus(&edit.field.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// Take what the field holds: a whole value, or one more `related_to` target.
    fn commit_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.props.edit.take() else { return };
        let text = edit.field.read(cx).text.trim().to_string();
        let value = if edit.append {
            if text.is_empty() {
                cx.notify();
                return;
            }
            let (mut items, inline) = self.relation_items();
            if !items.iter().any(|t| t == &text) {
                items.push(text);
            }
            if inline {
                Value::Inline(items)
            } else {
                Value::List(items)
            }
        } else {
            Value::Text(text)
        };
        cx.emit(EditorEvent::SetProperty(edit.key, value));
        cx.notify();
    }

    /// The area, or nothing when the file declares no properties.
    pub(super) fn props_el(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let doc = self.props.doc.clone()?;
        if doc.props.is_empty() && !doc.malformed {
            return None;
        }
        let count = doc.props.len();
        let relations: usize = doc
            .props
            .iter()
            .filter(|p| p.key == "related_to")
            .map(|p| match &p.value {
                Value::Inline(items) | Value::List(items) => items.len(),
                _ => 0,
            })
            .sum();
        let open = self.props.open;
        let summary = match relations {
            0 => format!("属性 · {count} 项"),
            n => format!("属性 · {count} 项 · {n} 个关系"),
        };
        let head = div()
            .id("props-head")
            .flex()
            .items_center()
            .gap(px(6.))
            .py(px(8.))
            .cursor_pointer()
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(Theme::text_caption())
            .hover(|s| s.text_color(Theme::text()))
            .child(icon(if open { "triangle-down" } else { "triangle-right" }, 12., color::muted_foreground()))
            .child(ui_text(summary))
            .on_click(cx.listener(|e, _, _, cx| {
                e.props.open = !e.props.open;
                cx.notify();
            }));
        let mut area = div()
            .w_full()
            .border_t_1()
            .border_color(Theme::line_divider())
            // A body mention just happened: offer the relation, never write it unasked.
            .when_some(self.props.suggest.clone(), |d, kb| {
                let add = kb.clone();
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .py(px(6.))
                        .text_size(px(12.))
                        .child(div().text_color(color::muted_foreground()).child(ui_text(format!("已引用 {kb}"))))
                        .child(
                            div()
                                .id("props-suggest-add")
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .bg(Theme::fill_hover_strong())
                                .cursor_pointer()
                                .hover(|d| d.bg(Theme::fill_pressed()))
                                .on_click(cx.listener(move |e, _, _, cx| {
                                    let (mut items, inline) = e.relation_items();
                                    if !items.iter().any(|t| t == &add) {
                                        items.push(add.clone());
                                    }
                                    e.set_relation(items, inline, cx);
                                }))
                                .child(ui_text(crate::settings::text("加入 related_to"))),
                        )
                        .child(
                            div()
                                .id("props-suggest-skip")
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .cursor_pointer()
                                .hover(|d| d.bg(Theme::fill_hover_strong()))
                                .on_click(cx.listener(|e, _, _, cx| {
                                    e.props.suggest = None;
                                    cx.notify();
                                }))
                                .child(ui_text(crate::settings::text("忽略"))),
                        ),
                )
            })
            .child(head);
        if !open {
            return Some(area.into_any_element());
        }
        if doc.malformed {
            let raw: Vec<String> = self.props.front.lines().take(RAW_LINES).map(str::to_string).collect();
            let more = self.props.front.lines().count() > RAW_LINES;
            area = area.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .pb(px(10.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .child(
                        div()
                            .text_color(color::muted_foreground())
                            .child(ui_text(crate::settings::text("未解析的 front matter，按原文只读显示"))),
                    )
                    .children(raw.into_iter().map(|line| {
                        div().text_color(Theme::text_caption()).child(ui_text(line))
                    }))
                    .when(more, |d| {
                        d.child(div().text_color(color::muted_foreground()).child(ui_text("…")))
                    }),
            );
            return Some(area.into_any_element());
        }
        let mut rows = div().flex().flex_col().gap(px(2.)).pb(px(10.));
        for (i, prop) in doc.props.iter().enumerate() {
            // `id` is what the relations and @ find this entry by: editing it would break them.
            let editable = prop.key != "id" && matches!(prop.value, Value::Text(_));
            let picking = self.props.picking.as_deref() == Some(prop.key.as_str());
            let editing = self.props.edit.as_ref().is_some_and(|e| e.key == prop.key);
            let value: AnyElement = if editing {
                match self.props.edit.as_ref() {
                    Some(e) => {
                        div()
                            .min_w_0()
                            .flex_1()
                            .h(px(20.))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(div().min_w_0().flex_1().child(e.field.clone()))
                            // The document's own keys take Enter before a field inside it does:
                            // a button commits, the same way Submit would.
                            .child(
                                div()
                                    .id(("prop-commit", i))
                                    .px(px(6.))
                                    .rounded(px(4.))
                                    .bg(Theme::fill_hover_strong())
                                    .cursor_pointer()
                                    .hover(|d| d.bg(Theme::fill_pressed()))
                                    .text_size(px(12.))
                                    .on_click(cx.listener(move |e, _, _, cx| e.commit_edit(cx)))
                                    .child(ui_text(crate::settings::text("确定"))),
                            )
                            .into_any_element()
                    }
                    None => div().into_any_element(),
                }
            } else if picking {
                let key = prop.key.clone();
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .children(STATUSES.iter().enumerate().map(|(n, s)| {
                        let (key, value) = (key.clone(), s.to_string());
                        div()
                            .id(("prop-status", (i * 8 + n) as u64))
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .bg(Theme::fill_hover_strong())
                            .cursor_pointer()
                            .hover(|d| d.bg(Theme::fill_pressed()))
                            .text_size(px(12.))
                            .on_click(cx.listener(move |e, _, _, cx| {
                                e.props.picking = None;
                                cx.emit(EditorEvent::SetProperty(key.clone(), Value::Text(value.clone())));
                                cx.notify();
                            }))
                            .child(ui_text(s.to_string()))
                    }))
                    .into_any_element()
            } else if prop.key == "status" && editable {
                let key = prop.key.clone();
                div()
                    .id(("prop-status-pick", i))
                    .cursor_pointer()
                    .on_click(cx.listener(move |e, _, _, cx| {
                        e.props.picking = Some(key.clone());
                        cx.notify();
                    }))
                    .child(tag(match &prop.value {
                        Value::Text(t) => t.clone(),
                        _ => String::new(),
                    }))
                    .into_any_element()
            } else if prop.key == "related_to" {
                // Chips that come off and a `+` that adds one: the relations are the
                // knowledge base's edges, so they are edited where they are read.
                let (items, inline) = match &prop.value {
                    Value::Inline(v) => (v.clone(), true),
                    Value::List(v) => (v.clone(), false),
                    _ => (Vec::new(), false),
                };
                let mut row = div().flex().flex_wrap().items_center().gap(px(4.));
                for (n, item) in items.iter().enumerate() {
                    let (label, rest) = (item.clone(), items.clone());
                    row = row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .bg(Theme::fill_hover_strong())
                            .text_size(px(12.))
                            .child(ui_text(label))
                            .child(
                                div()
                                    .id(("prop-rel-del", (i * 64 + n) as u64))
                                    .cursor_pointer()
                                    .hover(|d| d.text_color(Theme::text()))
                                    .on_click(cx.listener(move |e, _, _, cx| {
                                        let mut left = rest.clone();
                                        left.remove(n);
                                        e.set_relation(left, inline, cx);
                                    }))
                                    .child(ui_text("×")),
                            ),
                    );
                }
                row = row.child(
                    div()
                        .id(("prop-rel-add", i))
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(Theme::line_divider())
                        .cursor_pointer()
                        .hover(|d| d.bg(Theme::fill_hover_strong()))
                        .text_size(px(12.))
                        .on_click(cx.listener(|e, _, window, cx| {
                            e.begin_edit("related_to".to_string(), String::new(), true, window, cx);
                        }))
                        .child(ui_text("+")),
                );
                row.into_any_element()
            } else if editable {
                let (key, text) = (
                    prop.key.clone(),
                    match &prop.value {
                        Value::Text(t) => t.clone(),
                        _ => String::new(),
                    },
                );
                let shown = text.clone();
                div()
                    .id(("prop-edit", i))
                    .min_w_0()
                    .cursor_text()
                    .rounded(px(4.))
                    .px(px(4.))
                    .hover(|d| d.bg(Theme::fill_hover_strong()))
                    .on_click(cx.listener(move |e, _, window, cx| {
                        e.begin_edit(key.clone(), text.clone(), false, window, cx);
                    }))
                    .child(div().text_color(Theme::text_caption()).child(ui_text(shown)))
                    .into_any_element()
            } else {
                match &prop.value {
                    Value::Text(t) if t.is_empty() => div()
                        .text_color(color::muted_foreground())
                        .child(ui_text(crate::settings::text("空")))
                        .into_any_element(),
                    Value::Text(t) => div().text_color(Theme::text_caption()).child(ui_text(t.clone())).into_any_element(),
                    Value::Inline(items) | Value::List(items) => chips(items),
                    Value::Block { rows: lines, .. } => div()
                        .flex()
                        .flex_col()
                        .text_color(Theme::text_caption())
                        .children(lines.iter().map(|l| div().child(ui_text(l.clone()))))
                        .into_any_element(),
                }
            };
            rows = rows.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .py(px(2.))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .child(
                        div()
                            .w(px(132.))
                            .flex_none()
                            .truncate()
                            .text_color(color::muted_foreground())
                            .child(ui_text(prop.key.clone())),
                    )
                    .child(div().min_w_0().flex_1().flex().items_start().child(value)),
            );
        }
        Some(area.child(rows).into_any_element())
    }
}

fn tag(text: String) -> AnyElement {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(Theme::fill_hover_strong())
        .text_size(px(12.))
        .child(ui_text(text))
        .into_any_element()
}

fn chips(items: &[String]) -> AnyElement {
    if items.is_empty() {
        return div()
            .text_color(color::muted_foreground())
            .child(ui_text(crate::settings::text("空")))
            .into_any_element();
    }
    div()
        .flex()
        .flex_wrap()
        .gap(px(4.))
        .children(items.iter().map(|it| {
            div()
                .px(px(6.))
                .py(px(1.))
                .rounded(px(4.))
                .bg(Theme::fill_hover_strong())
                .text_size(px(12.))
                .child(ui_text(it.clone()))
        }))
        .into_any_element()
}
