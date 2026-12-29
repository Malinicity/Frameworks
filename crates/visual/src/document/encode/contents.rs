//! Records of tables and timelines.

use super::super::names::{CLOCKS, TRACKS, name};
use super::Writer;
use crate::semantic::{Content, Curve, Held, Key, Lanes, Timeline, Track};

impl Writer {
    pub(super) fn content(&mut self, content: &Content) {
        match &content.what {
            Held::Table(table) => {
                self.word("table ").number(content.id.number()).word(" ");
                self.text(&content.name);
                self.word(" of=").number(table.of.number());
                self.source(&table.source).line();
                for row in &table.rows {
                    self.word("row ").text(&row.name).typed(&row.value).line();
                }
                self.word("end table").line();
            }
            Held::Timeline(held) => {
                self.word("timeline ").number(content.id.number());
                self.word(" ").text(&content.name);
                self.timeline(held);
            }
            Held::Dialogue(held) => {
                self.word("dialogue ").number(content.id.number());
                self.word(" ").text(&content.name);
                self.dialogue(held);
            }
            Held::StateTree(held) => {
                self.word("statetree ").number(content.id.number());
                self.word(" ").text(&content.name);
                self.state_tree(held);
            }
            Held::Query(held) => {
                self.word("query ").number(content.id.number());
                self.word(" ").text(&content.name);
                self.query(held);
            }
            Held::Widget(held) => {
                self.word("widget ").number(content.id.number());
                self.word(" ").text(&content.name);
                self.widget(held);
            }
            Held::Animation(held) => {
                self.word("animation ").number(content.id.number());
                self.word(" ").text(&content.name);
                self.animation(held);
            }
        }
    }

    fn timeline(&mut self, held: &Timeline) {
        self.word(" owner=").number(held.owner.number());
        self.word(" tracks=").number(held.next_track);
        self.word(" keys=").number(held.next_key);
        self.word(" length=").number(held.length.get()).word(" ");
        self.word(name(&CLOCKS, held.clock).map_or("", |word| word));
        for (said, word) in [(held.repeats, " repeats"), (held.starts, " starts")] {
            if said {
                self.word(word);
            }
        }
        self.line();
        for track in &held.tracks {
            self.word("track ").number(track.id).word(" ");
            self.word(name(&TRACKS, track.sort).map_or("", |word| word));
            self.word(" ").text(&track.name).line();
            track.keys.iter().for_each(|key| self.key(track, key));
        }
        self.word("end timeline").line();
    }

    fn key(&mut self, track: &Track, key: &Key) {
        self.word("key ").number(key.id);
        self.word(" ").number(key.time.get());
        self.lanes(track, &key.value);
        match &key.curve {
            Curve::Linear => {}
            Curve::Constant => {
                self.word(" constant");
            }
            Curve::Cubic { arrive, leave } => {
                self.word(" cubic");
                self.lanes(track, arrive);
                self.lanes(track, leave);
            }
        }
        self.line();
    }

    fn lanes(&mut self, track: &Track, lanes: &Lanes) {
        for lane in lanes.iter().take(track.sort.lanes()) {
            self.word(" ").number(lane.get());
        }
    }
}
