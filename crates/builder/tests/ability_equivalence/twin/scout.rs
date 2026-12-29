//! What an actor's own graph does when an ability asks it for targets: it
//! hears the request as a signal of its component and answers it at once,
//! with a target each time and with nothing when there is none left.

use gas_godot::{AbilitySystemComponent, GasNotice};
use godot::classes::{INode, Node};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
struct Scout {
    base: Base<Node>,
    asked: u32,
}

#[godot_api]
impl INode for Scout {
    fn ready(&mut self) {
        if let Some(hero) = self.component("Hero") {
            hero.signals()
                .gameplay_event_received()
                .connect_other(&self.to_gd(), Self::heard);
        }
    }
}

impl Scout {
    fn component(&self, role: &str) -> Option<Gd<AbilitySystemComponent>> {
        let path = format!("../{role}/AbilitySystemComponent");
        self.base().try_get_node_as::<AbilitySystemComponent>(&path)
    }

    fn heard(&mut self, notice: Gd<GasNotice>) {
        let tag = notice.bind().event_tag().to_string();
        let found = match tag.as_str() {
            "Area.Seek" => {
                self.asked = 0;
                "Foe"
            }
            "Area.Next" => {
                self.asked += 1;
                if self.asked == 1 { "Far" } else { "" }
            }
            _ => return,
        };
        let Some(hero) = self.component("Hero") else {
            return;
        };
        let target = self.component(found).filter(|_| !found.is_empty());
        // What it sends is heard here too, while this call is still running.
        let _reentrant = self.base_mut();
        match target {
            Some(target) => {
                hero.bind()
                    .send_gameplay_event_about("Area.Hit".into(), 1.0, target);
            }
            None => {
                hero.bind().send_gameplay_event("Area.Hit".into(), 0.0);
            }
        }
    }
}
