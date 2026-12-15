use godot::classes::{EditorPlugin, IEditorPlugin, Label};
use godot::prelude::*;
use visual::{IntegerLiteral, emit_integer};

#[derive(GodotClass)]
#[class(tool, init, base=RefCounted)]
struct FrameworksSource {
    base: Base<RefCounted>,
}

#[godot_api]
impl FrameworksSource {
    #[func]
    fn generate(&self, value: i64) -> GString {
        GString::from(emit_integer(IntegerLiteral::new(value)).source())
    }

    #[func]
    fn expression_line(&self, value: i64) -> i64 {
        i64::from(emit_integer(IntegerLiteral::new(value)).expression_line())
    }
}

#[derive(GodotClass)]
#[class(tool, init, base=EditorPlugin)]
struct FrameworksEditor {
    panel: Option<Gd<Label>>,
    base: Base<EditorPlugin>,
}

#[godot_api]
impl IEditorPlugin for FrameworksEditor {
    fn enter_tree(&mut self) {
        if self.panel.is_some() {
            return;
        }
        let mut panel = Label::new_alloc();
        panel.set_text("Frameworks");
        // Keep the surface small while the product's canvas is evaluated.
        // This stable API also works without experimental editor dock bindings.
        #[allow(deprecated)]
        let _button = self
            .base_mut()
            .add_control_to_bottom_panel(&panel, "Frameworks");
        self.panel = Some(panel);
        godot::global::print(&["FRAMEWORKS_EDITOR_ATTACHED".to_variant()]);
    }

    fn exit_tree(&mut self) {
        if let Some(mut panel) = self.panel.take() {
            #[allow(deprecated)]
            self.base_mut().remove_control_from_bottom_panel(&panel);
            panel.queue_free();
            godot::global::print(&["FRAMEWORKS_EDITOR_DETACHED".to_variant()]);
        }
    }
}
