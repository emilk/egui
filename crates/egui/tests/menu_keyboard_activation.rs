//! Regression tests for keyboard activation inside menus.

use egui::{
    Context, Event, Id, Key, Modifiers, PointerButton, PopupCloseBehavior, Pos2, RawInput, Rect,
    vec2,
};

struct MenuTest {
    ctx: Context,
    time: f64,
    time_hits: u32,
    menu_shown: bool,
    submenu_shown: bool,
    nested_shown: bool,
    menu_rect: Rect,
    item_rect: Rect,
    textedit_id: Id,
    close_behavior: PopupCloseBehavior,
}

impl MenuTest {
    fn new() -> Self {
        Self::with_close_behavior(PopupCloseBehavior::CloseOnClick)
    }

    fn with_close_behavior(close_behavior: PopupCloseBehavior) -> Self {
        Self {
            ctx: Context::default(),
            time: 0.0,
            time_hits: 0,
            menu_shown: false,
            submenu_shown: false,
            nested_shown: false,
            menu_rect: Rect::NOTHING,
            item_rect: Rect::NOTHING,
            textedit_id: Id::NULL,
            close_behavior,
        }
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let raw_input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            time: Some(self.time),
            predicted_dt: 1.0 / 60.0,
            events,
            ..Default::default()
        };
        self.menu_shown = false;
        self.submenu_shown = false;
        self.nested_shown = false;
        let ctx = self.ctx.clone();
        let mut output = ctx.run_ui(raw_input, |ui| {
            egui::MenuBar::new()
                .config(
                    egui::containers::menu::MenuConfig::new().close_behavior(self.close_behavior),
                )
                .ui(ui, |ui| {
                    let menu = ui
                        .menu_button("Menu", |ui| {
                            self.menu_shown = true;
                            let item = ui.button("Item");
                            self.item_rect = item.rect;
                            if item.clicked() {
                                self.time_hits += 1;
                            }
                            let _ = ui.menu_button("Submenu", |ui| {
                                self.submenu_shown = true;
                                let _ = ui.button("Sub item");
                                let _ = ui.menu_button("Nested", |ui| {
                                    self.nested_shown = true;
                                    let _ = ui.button("Nested item");
                                });
                            });
                            let textedit = ui.text_edit_singleline(&mut String::new());
                            self.textedit_id = textedit.id;
                        })
                        .response;
                    self.menu_rect = menu.rect;
                });
        });
        output.textures_delta.clear();
    }

    fn run_until_settled(&mut self, events: Vec<Event>) {
        self.frame(events);
        for _ in 0..4 {
            self.frame(vec![]);
        }
    }

    fn click(&mut self, rect: Rect) {
        let pos = rect.center();
        self.run_until_settled(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ]);
    }

    fn press(&mut self, key: Key) {
        self.run_until_settled(vec![
            Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
            Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
        ]);
    }

    fn open_menu(&mut self) {
        self.frame(vec![]);
        self.click(self.menu_rect);
        assert!(self.menu_shown, "the menu should be open");
    }
}

#[test]
fn pointer_click_on_item_closes_menu() {
    let mut test = MenuTest::new();
    test.open_menu();
    test.click(test.item_rect);
    assert_eq!(test.time_hits, 1);
    assert!(
        !test.menu_shown,
        "a pointer click on an item should close the menu"
    );
}

#[test]
fn enter_on_item_closes_menu() {
    let mut test = MenuTest::new();
    test.open_menu();
    test.press(Key::ArrowDown);
    test.press(Key::Enter);
    assert_eq!(test.time_hits, 1);
    assert!(
        !test.menu_shown,
        "Enter on an item should close the menu, like a click does"
    );
}

#[test]
fn space_on_item_closes_menu() {
    let mut test = MenuTest::new();
    test.open_menu();
    test.press(Key::ArrowDown);
    test.press(Key::Space);
    assert_eq!(test.time_hits, 1);
    assert!(
        !test.menu_shown,
        "Space on an item should close the menu, like a click does"
    );
}

#[test]
fn enter_on_submenu_button_enters_the_submenu() {
    let mut test = MenuTest::new();
    test.open_menu();
    test.press(Key::ArrowDown);
    test.press(Key::ArrowDown);
    assert!(test.submenu_shown);
    test.press(Key::Enter);
    assert!(
        test.menu_shown && test.submenu_shown,
        "Enter on a submenu button should enter the submenu, not close the menu"
    );
}

#[test]
fn enter_on_nested_item_closes_all_menus() {
    let mut test = MenuTest::new();
    test.open_menu();
    test.press(Key::ArrowDown); // Submenu
    test.press(Key::ArrowRight); // enter the submenu
    test.press(Key::ArrowDown); // Nested
    test.press(Key::ArrowRight); // enter the nested submenu
    test.press(Key::Enter);
    assert!(
        !test.menu_shown && !test.submenu_shown && !test.nested_shown,
        "activating an item in a nested submenu should close the whole menu"
    );
}

#[test]
fn enter_in_text_edit_does_not_close_menu() {
    let mut test = MenuTest::new();
    test.open_menu();
    // Clicking into the text edit would close the menu, so focus it directly.
    let textedit_id = test.textedit_id;
    test.ctx.memory_mut(|mem| mem.request_focus(textedit_id));
    test.run_until_settled(vec![]);
    test.press(Key::Enter);
    assert!(
        test.menu_shown,
        "Enter in a text edit should not be treated as a menu activation"
    );
}

#[test]
fn enter_keeps_menu_open_when_clicks_are_only_closed_outside() {
    let mut test = MenuTest::with_close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    test.open_menu();
    test.press(Key::ArrowDown);
    test.press(Key::Enter);
    assert_eq!(test.time_hits, 1);
    assert!(
        test.menu_shown,
        "with CloseOnClickOutside a click on an item keeps the menu open, and so should Enter"
    );
}
