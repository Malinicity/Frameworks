//! What was done on the picture of a widget, carried out as one edit, so as one step of
//! history. A gesture that changes nothing makes none, and a refused one says why.

use crate::studio::Studio;
use crate::studio::designer::{GRID, places};
use visual::semantic::{WidgetEdit, WidgetGesture};

const NO_PICTURE: &str = "There is no picture of this widget: build, then Show preview";
const OLDER: &str = "This picture is older than the widget: build, then Show preview";

impl Studio {
    /// The edit `gesture` makes on the widget of the panel.
    fn gestured(&self, gesture: WidgetGesture) -> Result<Option<WidgetEdit>, &'static str> {
        let widget = self.content().and_then(|held| held.widget());
        let (widget, of) = widget.zip(self.widget_shown()).ok_or(NO_PICTURE)?;
        let picture = self.designer.picture().filter(|held| held.of == of);
        let picture = picture.ok_or(NO_PICTURE)?;
        let shown = picture.laid.as_ref().map_err(|_| NO_PICTURE)?;
        // Its rectangles are of a widget nobody knows: nothing is worked out from them.
        let built = picture.built.as_ref().ok_or(OLDER)?;
        let places = places(shown, built, widget);
        let grid = self.snap.then_some(GRID);
        widget.arrange(&places.areas, places.canvas, gesture, grid)
    }

    pub(super) fn arrange_control(&mut self, gesture: WidgetGesture) {
        self.designer.carried = None;
        self.contents.widget.picking = None;
        let edit = match self.gestured(gesture) {
            Ok(Some(edit)) => edit,
            Ok(None) => return,
            Err(why) => {
                self.refuse(why);
                return;
            }
        };
        let status = match gesture {
            WidgetGesture::Add { .. } => "Control added",
            WidgetGesture::Resize { .. } => "Control resized",
            WidgetGesture::Move { .. } | WidgetGesture::Nudge { .. } => "Control moved",
        };
        if matches!(edit, WidgetEdit::Insert { .. }) {
            self.make_control(status, edit);
        } else {
            self.edit_widget(status, edit);
        }
    }
}
