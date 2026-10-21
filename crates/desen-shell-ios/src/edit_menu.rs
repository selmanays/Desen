//! The core's edit menu as the iOS shell shows it (09 §5.10 item 4): which
//! menu UIKit is to present or dismiss after a tick's requests, and which
//! menu's actions may still reach the core.
//!
//! Each `edit-menu` request is a new generation. The last request of a
//! tick wins, and a later `edit-menu-close` in the same tick cancels it, so
//! the shell presents once, after the tick's other requests. A chosen
//! item's action names its generation; it reaches the core only while that
//! generation is live: a newer request, a close or the view's end ends it.
//! The text input's ticket names a text session, not one of two menus in
//! that session, so the menu needs its own identity.
//!
//! UIKit's `willDismiss` marks the start of a dismissal and is not ordered
//! against the chosen action's handler, so it does not end a generation:
//! it only stops the shown menu from being read again. The dismissal's
//! completion ends it, so a menu the user dismissed without choosing
//! leaves no action that could still run, also within one text session.
//! A chosen Select All carries the live generation's core token back
//! (09 §4.4 item 7); a dismissed generation is never shown again.
//!
//! A menu UIKit confirmed presenting (its `willPresent` came) is dismissed
//! before another one replaces it, by the shell when a newer menu is
//! wanted or the menu closes, or by UIKit itself; the latest wanted menu
//! waits until that dismissal completes. A menu UIKit has not presented is
//! replaced at once.

#![forbid(unsafe_code)]

use std::ffi::CStr;

use desen_frame::{EditCommand, EditMenuKind, Point, Rect};

/// One menu the core asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub generation: u64,
    pub kind: EditMenuKind,
    pub position: Point,
    pub anchor: Rect,
    pub commands: Vec<EditCommand>,
    /// The core's token for this menu, which its chosen Select All sends.
    pub token: u64,
}

impl Menu {
    /// The rectangle UIKit points the menu at: the anchor for a callout;
    /// none for a menu, which opens at its position (as on macOS).
    pub fn target(&self) -> Option<Rect> {
        match self.kind {
            EditMenuKind::Callout => Some(self.anchor),
            EditMenuKind::Menu => None,
        }
    }
}

/// What UIKit is to do after a tick's requests.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Present(Menu),
    Dismiss,
}

/// The view's edit menu.
#[derive(Debug, Default)]
pub struct EditMenu {
    last: u64,
    /// This tick's request, the last one so far.
    wanted: Option<Menu>,
    /// This tick asked to close.
    close_wanted: bool,
    /// The menu handed to UIKit and not yet dismissed.
    shown: Option<Menu>,
    /// The shown menu's generation once UIKit presents it (its
    /// `willPresent`), until it begins to dismiss it.
    presented: Option<u64>,
    /// A presented menu the shell dismissed, by generation, until its
    /// dismissal completes: a newer menu waits for it.
    dismissing: Option<u64>,
    /// The generation whose actions may still reach the core, with its
    /// core token.
    live: Option<(u64, u64)>,
    /// Tick request batches being applied, nested ones counted: no step is
    /// taken meanwhile, so the step after them sees every request, also
    /// when a UIKit call among them completed a dismissal.
    batch: u32,
    /// The view has ended.
    ended: bool,
}

impl EditMenu {
    pub fn new() -> EditMenu {
        EditMenu::default()
    }

    /// An `edit-menu` request: a new generation, replacing any earlier one.
    pub fn request(
        &mut self,
        kind: EditMenuKind,
        position: Point,
        anchor: Rect,
        commands: Vec<EditCommand>,
        token: u64,
    ) {
        self.last += 1;
        self.wanted = Some(Menu { generation: self.last, kind, position, anchor, commands, token });
        self.close_wanted = false;
        self.live = None;
    }

    /// An `edit-menu-close` request.
    pub fn close(&mut self) {
        self.wanted = None;
        self.close_wanted = true;
        self.live = None;
    }

    /// A tick's requests start to apply.
    pub fn begin_requests(&mut self) {
        self.batch += 1;
    }

    /// A tick's requests are applied; the step comes after them.
    pub fn end_requests(&mut self) {
        self.batch = self.batch.saturating_sub(1);
    }

    /// What to do once the tick's requests are applied, or once a
    /// dismissal a newer menu waited for completed. No step is taken while
    /// requests apply: the wanted menu and a close keep for the step after
    /// them. A presented menu is the shown and live one before UIKit is
    /// called, so the delegate can read it while UIKit presents it. A menu
    /// UIKit presents goes first (`Dismiss`) when a newer one is wanted or
    /// the menu closes; while that dismissal runs, the latest wanted menu
    /// waits and comes up at the `take` after it completed. Nothing else is
    /// kept for a later tick: a tick without a request never reopens a
    /// dismissed menu.
    pub fn take(&mut self) -> Option<Step> {
        if self.ended || self.batch > 0 {
            return None;
        }
        if self.dismissing.is_some() {
            // The latest wanted menu waits; a close cancelled it, and
            // nothing else is shown to dismiss.
            self.close_wanted = false;
            return None;
        }
        if let Some(menu) = self.wanted.take() {
            self.close_wanted = false;
            if self.shown.as_ref().is_some_and(|old| self.presented == Some(old.generation)) {
                self.dismissing = self.shown.take().map(|old| old.generation);
                self.presented = None;
                self.wanted = Some(menu);
                return Some(Step::Dismiss);
            }
            self.shown = Some(menu.clone());
            self.live = Some((menu.generation, menu.token));
            return Some(Step::Present(menu));
        }
        if std::mem::take(&mut self.close_wanted) {
            self.live = None;
            let old = self.shown.take()?;
            if self.presented == Some(old.generation) {
                self.presented = None;
                self.dismissing = Some(old.generation);
            }
            return Some(Step::Dismiss);
        }
        None
    }

    /// The shown menu of `generation`, for UIKit's delegate calls.
    pub fn menu(&self, generation: u64) -> Option<&Menu> {
        self.shown.as_ref().filter(|menu| menu.generation == generation)
    }

    /// UIKit presents the shown menu of `generation` (its `willPresent`):
    /// a newer menu now waits for it to go. An older generation's is not
    /// heard.
    pub fn presented(&mut self, generation: u64) {
        if self.shown.as_ref().is_some_and(|menu| menu.generation == generation) {
            self.presented = Some(generation);
        }
    }

    /// UIKit began to dismiss the menu of `generation`. An older menu's
    /// dismissal (UIKit dismisses it on a new present) leaves the newer
    /// one shown. A presented menu's dismissal makes a newer menu wait for
    /// its completion; its chosen action stays live until then.
    pub fn dismissed(&mut self, generation: u64) {
        if self.shown.as_ref().is_some_and(|menu| menu.generation == generation) {
            self.shown = None;
        }
        if self.presented == Some(generation) {
            self.dismissing = Some(generation);
            self.presented = None;
        }
    }

    /// UIKit finished dismissing the menu of `generation`: its actions end,
    /// unless a newer generation is already the live one, and a newer menu
    /// that waited for it may come up. An older dismissal's completion
    /// leaves a newer one waiting.
    pub fn dismissal_done(&mut self, generation: u64) {
        if self.live.is_some_and(|(live, _)| live == generation) {
            self.live = None;
        }
        if self.dismissing == Some(generation) {
            self.dismissing = None;
        }
    }

    /// Whether an action of `generation`'s menu may reach the core.
    pub fn accept(&self, generation: u64) -> bool {
        self.chosen(generation).is_some()
    }

    /// The core token an action of `generation`'s menu sends, while that
    /// generation is live.
    pub fn chosen(&self, generation: u64) -> Option<u64> {
        self.live.filter(|&(live, _)| !self.ended && live == generation).map(|(_, token)| token)
    }

    /// Whether the view ended.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// The view ended: no menu is presented or acted on again.
    pub fn end(&mut self) {
        self.ended = true;
        self.wanted = None;
        self.close_wanted = false;
        self.shown = None;
        self.presented = None;
        self.dismissing = None;
        self.live = None;
    }
}

/// An item's title and the responder action it runs: the actions UIKit's
/// standard edit commands send, which the view answers.
pub fn item(command: EditCommand) -> (&'static str, &'static CStr) {
    match command {
        EditCommand::Cut => ("Cut", c"cut:"),
        EditCommand::Copy => ("Copy", c"copy:"),
        EditCommand::Paste => ("Paste", c"paste:"),
        EditCommand::SelectAll => ("Select All", c"selectAll:"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [EditCommand; 4] =
        [EditCommand::Cut, EditCommand::Copy, EditCommand::Paste, EditCommand::SelectAll];

    fn point(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    fn rect() -> Rect {
        Rect { x: 10.0, y: 20.0, width: 30.0, height: 4.0 }
    }

    fn present(step: Option<Step>) -> Menu {
        match step {
            Some(Step::Present(menu)) => menu,
            other => panic!("expected a present, got {other:?}"),
        }
    }

    #[test]
    fn a_tick_presents_its_last_menu_and_a_later_close_cancels_it() {
        let mut menu = EditMenu::new();
        menu.request(EditMenuKind::Menu, point(1.0, 1.0), rect(), vec![EditCommand::SelectAll], 7);
        menu.request(EditMenuKind::Callout, point(2.0, 2.0), rect(), ALL.to_vec(), 7);
        let shown = present(menu.take());
        assert_eq!((shown.generation, shown.kind, shown.commands), (2, EditMenuKind::Callout, ALL.to_vec()));
        assert_eq!(menu.take(), None, "nothing is kept for the next tick");

        menu.request(EditMenuKind::Menu, point(3.0, 3.0), rect(), ALL.to_vec(), 7);
        menu.close();
        assert_eq!(
            menu.take(),
            Some(Step::Dismiss),
            "the close of the same tick wins and dismisses the shown one"
        );
        assert!(menu.menu(2).is_none() && !menu.accept(2) && !menu.accept(3));

        menu.close();
        menu.request(EditMenuKind::Menu, point(4.0, 4.0), rect(), ALL.to_vec(), 7);
        assert_eq!(present(menu.take()).generation, 4, "a request after the close of the same tick opens");
    }

    #[test]
    fn the_delegate_reads_the_menu_while_it_is_presented() {
        let mut menu = EditMenu::new();
        menu.request(
            EditMenuKind::Callout,
            point(5.0, 6.0),
            rect(),
            vec![EditCommand::Copy, EditCommand::SelectAll],
            7,
        );
        let shown = present(menu.take());
        assert_eq!(menu.menu(shown.generation), Some(&shown), "readable during UIKit's present");
        assert_eq!(shown.target(), Some(rect()), "a callout points at the anchor");
        menu.request(EditMenuKind::Menu, point(5.0, 6.0), rect(), ALL.to_vec(), 7);
        let next = present(menu.take());
        assert!(menu.menu(shown.generation).is_none(), "an older generation is not read");
        assert_eq!(next.target(), None, "a menu opens at its position");
    }

    #[test]
    fn an_old_dismissal_leaves_the_new_menu_and_a_normal_one_is_not_reopened() {
        let mut menu = EditMenu::new();
        menu.request(EditMenuKind::Callout, point(1.0, 1.0), rect(), ALL.to_vec(), 7);
        let first = present(menu.take());
        menu.request(EditMenuKind::Callout, point(2.0, 2.0), rect(), ALL.to_vec(), 7);
        let second = present(menu.take());
        menu.dismissed(first.generation);
        assert!(menu.menu(second.generation).is_some(), "the replaced menu's dismissal keeps the new one");
        assert!(menu.accept(second.generation));
        menu.dismissed(second.generation);
        assert!(menu.menu(second.generation).is_none());
        assert_eq!(menu.take(), None, "a tick without a request does not reopen it");
        assert_eq!(menu.take(), None);
    }

    #[test]
    fn a_chosen_action_reaches_the_core_only_while_its_generation_is_live() {
        let mut menu = EditMenu::new();
        menu.request(EditMenuKind::Callout, point(1.0, 1.0), rect(), ALL.to_vec(), 7);
        let first = present(menu.take()).generation;
        menu.dismissed(first);
        assert!(menu.accept(first), "UIKit's dismissal starts before the handler runs: still live");

        // A newer menu in the same text session ends the older one at once.
        menu.request(EditMenuKind::Callout, point(2.0, 2.0), rect(), ALL.to_vec(), 7);
        assert!(!menu.accept(first), "refused even before the new menu is presented");
        let second = present(menu.take()).generation;
        assert!(!menu.accept(first) && menu.accept(second));

        // A close ends it.
        menu.close();
        assert!(!menu.accept(second));
        assert_eq!(menu.take(), Some(Step::Dismiss));
        assert!(!menu.accept(second));

        // A dismissal the user made without choosing ends it once it completes,
        // with no close from the core and the same text session.
        menu.request(EditMenuKind::Callout, point(2.5, 2.5), rect(), ALL.to_vec(), 7);
        let kept = present(menu.take()).generation;
        menu.dismissed(kept);
        assert!(menu.accept(kept), "not at the dismissal's start");
        menu.dismissal_done(kept);
        assert!(!menu.accept(kept), "a kept action of the dismissed menu is refused");

        // An older menu's completion leaves the newer one live.
        menu.request(EditMenuKind::Callout, point(2.6, 2.6), rect(), ALL.to_vec(), 7);
        let older = present(menu.take()).generation;
        menu.request(EditMenuKind::Callout, point(2.7, 2.7), rect(), ALL.to_vec(), 7);
        let newer = present(menu.take()).generation;
        menu.dismissed(older);
        menu.dismissal_done(older);
        assert!(menu.accept(newer) && !menu.accept(older));
        menu.close();
        assert_eq!(menu.take(), Some(Step::Dismiss));

        // The view's end ends everything, and nothing is presented after it.
        menu.request(EditMenuKind::Menu, point(3.0, 3.0), rect(), ALL.to_vec(), 7);
        let third = present(menu.take()).generation;
        assert!(!menu.ended());
        menu.end();
        assert!(menu.ended() && !menu.accept(third));
        menu.request(EditMenuKind::Menu, point(4.0, 4.0), rect(), ALL.to_vec(), 7);
        assert_eq!(menu.take(), None);
        assert!(!menu.accept(third + 1));
    }

    #[test]
    fn a_chosen_select_all_names_only_its_live_menus_token() {
        let mut menu = EditMenu::new();
        menu.request(EditMenuKind::Callout, point(1.0, 1.0), rect(), ALL.to_vec(), 41);
        let first = present(menu.take());
        assert_eq!((first.token, menu.chosen(first.generation)), (41, Some(41)));
        menu.dismissed(first.generation);
        assert_eq!(menu.chosen(first.generation), Some(41), "UIKit's dismissal starts before the handler");

        // The core's fresh callout is a new generation with a new token; the
        // old menu's completion does not end it.
        menu.request(EditMenuKind::Callout, point(1.0, 1.0), rect(), ALL.to_vec(), 42);
        assert_eq!(menu.chosen(first.generation), None, "a newer request ends the old token at once");
        let second = present(menu.take());
        menu.dismissal_done(first.generation);
        assert_eq!(menu.chosen(second.generation), Some(42));

        // A dismissed menu is not shown again with its old commands or anchor.
        menu.dismissed(second.generation);
        menu.dismissal_done(second.generation);
        assert_eq!(menu.chosen(second.generation), None);
        assert_eq!(menu.take(), None, "nothing reopens the dismissed menu");

        // A close and the view's end end it.
        menu.request(EditMenuKind::Callout, point(1.0, 1.0), rect(), ALL.to_vec(), 43);
        let third = present(menu.take()).generation;
        menu.close();
        assert_eq!(menu.chosen(third), None);
        menu.request(EditMenuKind::Callout, point(1.0, 1.0), rect(), ALL.to_vec(), 44);
        let fourth = present(menu.take()).generation;
        menu.end();
        assert_eq!(menu.chosen(fourth), None);
    }

    #[test]
    fn a_menu_uikit_presents_goes_before_a_newer_one_comes_up() {
        // The n-th request's menu opens at x = n.
        let callout = |menu: &mut EditMenu, n: u64| {
            menu.request(EditMenuKind::Callout, point(n as f32, 1.0), rect(), ALL.to_vec(), n);
        };
        let mut menu = EditMenu::new();
        // A menu UIKit has not presented is replaced at once.
        callout(&mut menu, 1);
        let first = present(menu.take());
        callout(&mut menu, 2);
        let second = present(menu.take());
        assert_eq!(second.position.x, 2.0, "an unpresented menu does not hold a newer one");

        // Once UIKit presents it, a newer request dismisses it first, and the
        // latest request waits until that dismissal completes.
        menu.presented(second.generation);
        callout(&mut menu, 3);
        assert_eq!(menu.take(), Some(Step::Dismiss), "the presented menu goes first");
        assert_eq!(menu.take(), None, "the newer one waits");
        callout(&mut menu, 4);
        assert_eq!(menu.take(), None, "the latest one waits too");
        menu.dismissed(second.generation);
        assert_eq!(menu.take(), None, "not at the dismissal's start");
        menu.dismissal_done(first.generation);
        assert_eq!(menu.take(), None, "an older dismissal's completion does not end the wait");
        menu.dismissal_done(second.generation);
        let latest = present(menu.take());
        assert_eq!((latest.generation, latest.position.x), (4, 4.0), "the latest request comes up");
        assert!(menu.accept(latest.generation));
        menu.dismissal_done(second.generation);
        assert!(menu.accept(latest.generation), "a stale completion leaves the newer menu live");

        // A close while a newer menu waits cancels it.
        menu.presented(latest.generation);
        callout(&mut menu, 5);
        assert_eq!(menu.take(), Some(Step::Dismiss));
        menu.close();
        assert_eq!(menu.take(), None);
        menu.dismissed(latest.generation);
        menu.dismissal_done(latest.generation);
        assert_eq!(menu.take(), None, "the closed request is not presented");

        // A dismissal UIKit starts itself: the menu's action stays live until
        // it completes, and a newer request waits for it.
        callout(&mut menu, 6);
        let sixth = present(menu.take());
        menu.presented(sixth.generation);
        menu.dismissed(sixth.generation);
        assert!(menu.accept(sixth.generation), "its action is live at the dismissal's start");
        callout(&mut menu, 7);
        assert_eq!(menu.take(), None, "a newer request waits for that dismissal");
        menu.dismissal_done(sixth.generation);
        let seventh = present(menu.take());
        assert_eq!((seventh.generation, seventh.position.x), (7, 7.0), "then it comes up");

        // A completion while a tick's requests apply takes no step: a close
        // later in the same requests wins, and nested requests count.
        callout(&mut menu, 8);
        let eighth = present(menu.take());
        menu.presented(eighth.generation);
        menu.dismissed(eighth.generation);
        menu.begin_requests();
        callout(&mut menu, 9);
        menu.dismissal_done(eighth.generation);
        assert_eq!(menu.take(), None, "no step while the requests apply");
        menu.close();
        menu.end_requests();
        assert_eq!(menu.take(), None, "the later close wins over the newer menu");
        menu.begin_requests();
        menu.begin_requests();
        callout(&mut menu, 10);
        menu.end_requests();
        assert_eq!(menu.take(), None, "an outer batch still applies");
        menu.end_requests();
        assert_eq!(present(menu.take()).position.x, 10.0, "the step after the requests presents");
    }

    #[test]
    fn items_keep_the_cores_order_and_the_standard_actions() {
        let items: Vec<_> = ALL.iter().map(|&c| item(c)).collect();
        assert_eq!(
            items,
            [("Cut", c"cut:"), ("Copy", c"copy:"), ("Paste", c"paste:"), ("Select All", c"selectAll:")]
        );
    }
}
