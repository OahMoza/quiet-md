//! Keyboard focus, as Radix has it: a control shows its ring only when the keyboard put the focus
//! there (`:focus-visible`), Tab and ⇧Tab walk the window's controls in order, a dialog or a menu
//! keeps them inside itself while it is open (`FocusScope`'s trap) and hands the focus back to
//! whoever had it when it closes. See docs/design/FOCUS.md.
//!
//! ```ignore
//! // the window's root: Tab / ⇧Tab, and when rings show
//! focus::root(div().id("workspace").track_focus(&self.focus))
//! // a layer that holds the keyboard while open, kept in the view
//! self.layer.sync(open, window, cx);
//! Dialog::new("x").keys(&self.layer, …)
//! ```
//!
//! A pointer click doesn't move the focus onto a button (macOS, and Safari): the caret stays in the
//! document while the header's buttons are used; the keyboard reaches them with Tab.

use gpui::prelude::FluentBuilder;
use gpui::*;
use std::cell::{Cell, RefCell};

thread_local! {
    /// The last key or click was a key: a focused control shows its ring. GPUI's own modality
    /// (`last_input_was_keyboard`) turns with every mouse move; a browser's `:focus-visible` keeps
    /// the ring until the pointer clicks.
    static VISIBLE: Cell<bool> = const { Cell::new(false) };
    /// Controls asking to be focused when the layer around them opens (`autofocus`), this frame.
    static AUTOFOCUS: RefCell<Vec<WeakFocusHandle>> = const { RefCell::new(Vec::new()) };
    /// Layers that took the focus without a `Scope` to give it back (a menu: it just stops being
    /// drawn), each with whom it took it from, latest last.
    static RETURN: RefCell<Vec<(WeakFocusHandle, WeakFocusHandle)>> = const { RefCell::new(Vec::new()) };
}

/// The keyboard moved the focus last: focused controls show their ring.
pub fn visible() -> bool { VISIBLE.with(|v| v.get()) }

/// The keyboard just moved the focus (F6, a menu's arrows): its ring shows.
pub fn show(window: &mut Window) { set_visible(true, window) }

fn set_visible(on: bool, window: &mut Window) {
    if VISIBLE.with(|v| v.replace(on)) != on { window.refresh(); }
}

/// The focus ring (shadcn's `focus-visible:ring-[3px] focus-visible:ring-ring/50`): a 3pt `ring/50`
/// band just outside a box with corners `r`, drawn as a hollow overlay so a control without a fill
/// (ghost, link) shows a ring, not a blot (a spread shadow under a clear box fills it). Its parent
/// must be positioned (`relative` or `absolute`).
pub fn ring(r: f32) -> Div {
    let w = RING_W;
    div().absolute().top(px(-w)).left(px(-w)).right(px(-w)).bottom(px(-w)).rounded(px(r + w)).border(px(w)).border_color(super::color::focus_ring())
}
/// The ring's width (`ring-[3px]`).
pub const RING_W: f32 = 3.;

/// The focus handle of the control `id` (a tab stop), kept while it is drawn.
pub fn handle(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window.use_keyed_state((id.clone(), "focus"), cx, |_, cx| cx.focus_handle().tab_stop(true)).read(cx).clone()
}

/// A control's focus: in the tab order, the ring (corners `r`) while the keyboard put the focus on
/// it (`visible`), `bordered` controls with a `ring` border too, and no focus from a pointer click
/// (the click still runs; ↩ and space click it from the keyboard, GPUI's own). `autofocus` asks
/// for the focus when the layer around it opens. Needs the element's id.
pub fn control(mut e: Stateful<Div>, r: f32, bordered: bool, autofocus: bool, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let Some(id) = e.interactivity().element_id.clone() else { return e };
    let h = handle(&id, window, cx);
    control_with(e, h, r, bordered, autofocus, window)
}

/// `control` with a handle its owner keeps (a group whose arrows move the focus, Radix's
/// `RovingFocusGroup`: the owner says which member is the tab stop, `FocusHandle::tab_stop`).
pub fn control_with(e: Stateful<Div>, h: FocusHandle, r: f32, bordered: bool, autofocus: bool, window: &mut Window) -> Stateful<Div> {
    if autofocus { self::autofocus(&h); }
    let shown = visible() && h.is_focused(window);
    let mut e = e.track_focus(&h).key_context("Button")
        // runs before the element's own focus-on-press (same element, later listener, bubble phase)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default());
    if !shown { return e }
    let positioned = e.style().position.is_some();
    e.when(!positioned, |d| d.relative()).when(bordered, |d| d.border_color(super::color::ring())).child(ring(r))
}

/// A click handler for a control that answers the pointer on press (a menu's trigger opens on mouse
/// down): it runs only for the keyboard's click (↩ or space on it), so the press isn't answered twice.
pub fn keyboard_click(f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |ev, window, cx| if matches!(ev, ClickEvent::Keyboard(_)) { f(ev, window, cx) }
}

/// A control that still answers the pointer but leaves the tab order (disabled, or one of a group
/// the arrow keys move through).
pub fn skip<E: InteractiveElement>(e: E) -> E { e.tab_stop(false) }

/// The keyboard is on a button (`control`): ↩ is that button's, not the dialog's default. A dialog's
/// or a view's ↩ handler asks first and lets the key through (`cx.propagate()`), so GPUI clicks it.
pub fn on_button(window: &Window) -> bool { window.context_stack().iter().any(|c| c.contains("Button")) }

/// A window's root: Tab and ⇧Tab step through the tab stops when nothing inside took them (the
/// editor indents, a table moves between cells, a field with `tab_events` moves its own way), a key
/// shows the focused control's ring, a click hides it.
pub fn root<E: InteractiveElement>(e: E) -> E {
    e.capture_key_down(|_, window, _| set_visible(true, window))
        .capture_any_mouse_down(|_, window, _| set_visible(false, window))
        .on_key_down(|ev, window, cx| {
            if ev.keystroke.key != "tab" || ev.keystroke.modifiers.platform || ev.keystroke.modifiers.control || ev.keystroke.modifiers.alt { return }
            step(!ev.keystroke.modifiers.shift, None, window, cx);
            cx.stop_propagation();
        })
}

/// The next (or previous) of `stops` after `at`, round the end; the first (or last) when `at` isn't
/// one of them.
pub fn pick<T: PartialEq>(stops: &[T], at: Option<&T>, forward: bool) -> Option<usize> {
    let n = stops.len();
    if n == 0 { return None }
    Some(match at.and_then(|a| stops.iter().position(|s| s == a)) {
        Some(i) if forward => (i + 1) % n,
        Some(i) => (i + n - 1) % n,
        None if forward => 0,
        None => n - 1,
    })
}

/// The tab stops last drawn inside `scope` (all of them without one), in tab order.
pub fn stops(scope: Option<&FocusHandle>, window: &mut Window) -> Vec<FocusHandle> {
    let all = window.tab_stops();
    match scope { Some(s) => all.into_iter().filter(|h| h != s && s.contains(h, window)).collect(), None => all }
}

/// Moves the focus to the next (`forward`) or previous tab stop, kept inside `scope` (a trap) if
/// given. False when there is none.
pub fn step(forward: bool, scope: Option<&FocusHandle>, window: &mut Window, cx: &mut App) -> bool {
    let stops = stops(scope, window);
    let at = window.focused(cx);
    let Some(i) = pick(&stops, at.as_ref(), forward) else { return false };
    window.focus(&stops[i], cx);
    set_visible(true, window);
    true
}

/// Marks a control the focus goes to when the layer around it opens (Radix's `autoFocus`; the
/// primary button of a confirmation, the field of a form). Call while it renders.
pub fn autofocus(handle: &FocusHandle) {
    AUTOFOCUS.with(|a| {
        let mut a = a.borrow_mut();
        a.retain(|h| h.upgrade().is_some());
        if a.len() > 64 { a.clear(); }
        a.push(handle.downgrade());
    });
}

/// Once the layer `scope` (just focused) is drawn, the focus goes to the control marked `autofocus`
/// inside it: for a layer that keeps its own handle rather than a `Scope`.
pub fn enter_later(scope: &FocusHandle, window: &mut Window) {
    let scope = scope.clone();
    window.on_next_frame(move |window, cx| if scope.contains_focused(window, cx) { enter(&scope, false, window, cx) });
}

/// Where the focus goes as `scope` opens: an `autofocus` control inside it, else its first tab stop
/// (`first`), else the scope itself.
fn enter(scope: &FocusHandle, first: bool, window: &mut Window, cx: &mut App) {
    let marked = AUTOFOCUS.with(|a| a.borrow().iter().filter_map(|h| h.upgrade()).find(|h| h.is_rendered(window) && scope.contains(h, window)));
    let target = marked.or_else(|| if first { stops(Some(scope), window).into_iter().next() } else { None });
    if let Some(t) = target { window.focus(&t, cx); }
}

/// A layer that holds the keyboard while it is open (a dialog, a popover, a menu): `sync` it with
/// whether it is open each time the window draws. Opening, it takes the focus from whoever had it,
/// then (once drawn) gives it to the control marked `autofocus` inside, else its first control (as
/// Radix's Dialog; not with `stay`); closing, it gives the focus back, unless something else took it meanwhile (a page opened
/// by 确定). Its handle goes on the layer's container (`trap`).
pub struct Scope { pub handle: FocusHandle, prev: Option<FocusHandle>, open: bool, first: bool }
impl Scope {
    pub fn new(cx: &mut App) -> Self { Scope { handle: cx.focus_handle(), prev: None, open: false, first: true } }
    /// Opening, the focus stays on the layer itself unless a control is marked `autofocus` (a layer
    /// whose keys are its own: ↑ ↓ through a list, typing into a search).
    pub fn stay(mut self) -> Self { self.first = false; self }
    pub fn is_open(&self) -> bool { self.open }
    pub fn sync(&mut self, open: bool, window: &mut Window, cx: &mut App) {
        if open == self.open { return }
        self.open = open;
        if open {
            self.prev = window.focused(cx).filter(|f| *f != self.handle);
            window.focus(&self.handle, cx);
            let (scope, first) = (self.handle.clone(), self.first);
            window.on_next_frame(move |window, cx| if scope.contains_focused(window, cx) { enter(&scope, first, window, cx) });
        } else if let Some(p) = self.prev.take() && (self.handle.contains_focused(window, cx) || window.focused(cx).is_none()) {
            window.focus(&p, cx);
        }
    }
}

/// `layer` took the focus from `back`: when it closes with the focus inside, `restore` gives it back.
pub fn took(layer: &FocusHandle, back: Option<FocusHandle>, window: &Window) {
    let Some(back) = back.filter(|b| b != layer) else { return };
    RETURN.with(|r| {
        let mut r = r.borrow_mut();
        // layers no longer drawn here, or whose owner is gone, have closed without needing it
        r.retain(|(l, b)| b.upgrade().is_some() && l.upgrade().is_some_and(|l| l.is_rendered(window) || !b.upgrade().is_some_and(|b| b.is_rendered(window))));
        r.push((layer.downgrade(), back.downgrade()));
    });
}

/// The focus fell off the window (what had it is no longer drawn: a menu closed): back to whoever
/// the latest closed layer took it from, if that is still drawn in this window. A window's root calls
/// it from `on_focus_lost`; false leaves the choice to it.
pub fn restore(window: &mut Window, cx: &mut App) -> bool {
    let back = RETURN.with(|r| {
        let mut r = r.borrow_mut();
        let i = r.iter().rposition(|(l, b)| !l.upgrade().is_some_and(|l| l.is_rendered(window)) && b.upgrade().is_some_and(|b| b.is_rendered(window)))?;
        let (_, b) = r.remove(i);
        b.upgrade()
    });
    match back { Some(b) => { window.focus(&b, cx); true } None => false }
}

/// A layer's container: tracks `scope`'s handle and keeps Tab and ⇧Tab among the controls inside.
pub fn trap<E: InteractiveElement>(e: E, scope: &FocusHandle) -> E {
    let s = scope.clone();
    e.track_focus(scope).on_key_down(move |ev, window, cx| {
        if ev.keystroke.key != "tab" || ev.keystroke.modifiers.platform || ev.keystroke.modifiers.control || ev.keystroke.modifiers.alt { return }
        step(!ev.keystroke.modifiers.shift, Some(&s), window, cx);
        cx.stop_propagation();
    })
}

#[cfg(test)]
mod tests {
    use super::pick;

    #[test]
    fn tab_wraps_round() {
        let s = ["a", "b", "c"];
        assert_eq!(pick(&s, Some(&"a"), true), Some(1));
        assert_eq!(pick(&s, Some(&"c"), true), Some(0), "past the last: the first");
        assert_eq!(pick(&s, Some(&"a"), false), Some(2), "before the first: the last");
        assert_eq!(pick(&s, Some(&"b"), false), Some(0));
    }

    #[test]
    fn from_outside_the_first_or_last() {
        let s = ["a", "b", "c"];
        assert_eq!(pick(&s, None, true), Some(0));
        assert_eq!(pick(&s, Some(&"z"), true), Some(0), "the trap's own container: its first control");
        assert_eq!(pick(&s, Some(&"z"), false), Some(2));
        assert_eq!(pick::<&str>(&[], None, true), None);
        assert_eq!(pick(&["a"], Some(&"a"), true), Some(0), "one stop keeps it");
    }
}
