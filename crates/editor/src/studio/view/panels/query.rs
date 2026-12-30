//! The panel of a spatial query: where its points come from, its tests in the
//! order they are written, and how many are kept.

use super::state_tree::{labelled, words};
use crate::studio::contents::{Msg, QueryMsg, query_runs_as, query_title as title};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use visual::semantic::{
    CURVES, FROM, GENERATORS, MEASURES, Measure, PICKS, Query, QueryField, QueryTest, SPACES,
    TestPart,
};

const INPUT: u32 = 130;

const fn say(message: QueryMsg) -> Message {
    Message::Content(Msg::Query(message))
}

fn muted<'a>(content: &'a str) -> Element<'a, Message> {
    text(content).size(11).color(theme::colors().muted).into()
}

/// The button that adds a test of the measure at this place of the list.
const ADD: [&str; 6] = [
    "+  Distance",
    "+  Height",
    "+  Path",
    "+  Visible",
    "+  Room",
    "+  Project",
];

impl Studio {
    pub(in crate::studio) fn query_view(&self) -> Element<'_, Message> {
        let Some(query) = self.content().and_then(|held| held.query()) else {
            let hint = text("Choose a spatial query to see its tests.").size(12);
            return container(hint).padding(14).into();
        };
        let tests = ADD.iter().zip(MEASURES);
        let commands =
            uniform(tests.map(|(label, word)| action(label, Some(say(QueryMsg::AddTest(word))))));
        let hint = "A state runs this query; its StateTreeRunner gives the places it keeps.";
        let toolbar = column![commands, muted(hint)].spacing(4);
        let mut fields = column![self.query_about(query), self.query_points_from(query)]
            .spacing(8)
            .padding([4, 10]);
        for (at, test) in query.tests.iter().enumerate() {
            fields = fields.push(self.query_test(query, at, test));
        }
        fields = fields.push(self.query_keeps(query));
        fields = fields.push(
            text(query_runs_as(query))
                .size(11)
                .color(theme::colors().muted),
        );
        column![
            toolbar.padding([4, 10]),
            self.refusal_line(),
            scrollable(fields).height(Fill).width(Fill),
        ]
        .into()
    }

    fn query_input<'a>(
        &'a self,
        query: &Query,
        label: &'static str,
        part: QueryField,
        held: String,
    ) -> Element<'a, Message> {
        let shown = self.contents.query.text(query, part, held);
        let input = text_input(label, &shown)
            .on_input(move |text| say(QueryMsg::Type(part, text)))
            .on_submit(say(QueryMsg::Commit(part)))
            .padding([4, 8])
            .size(12)
            .width(INPUT);
        labelled(label, crate::access::field(label, input))
    }

    fn query_about<'a>(&'a self, query: &Query) -> Element<'a, Message> {
        let space = SPACES.get(usize::from(query.volume));
        let pick = |word| say(QueryMsg::Set(QueryField::Space, word));
        let world = words(
            "World",
            SPACES.to_vec(),
            space.map_or("volume", |held| *held),
            pick,
        );
        let group = String::from(&*query.targets);
        row![
            world,
            self.query_input(query, "Group of targets", QueryField::Targets, group),
            self.query_input(
                query,
                "Layer mask",
                QueryField::Mask,
                query.mask.to_string()
            ),
        ]
        .spacing(8)
        .align_y(iced::alignment::Vertical::Bottom)
        .wrap()
        .into()
    }

    fn query_points_from<'a>(&'a self, query: &Query) -> Element<'a, Message> {
        let pick = |word| say(QueryMsg::Set(QueryField::Generator, word));
        let shape = query.generator.word();
        let mut line = row![words("Points from", GENERATORS.to_vec(), shape, pick)]
            .spacing(8)
            .align_y(iced::alignment::Vertical::Bottom);
        for (at, (label, number)) in query.generator.numbers().enumerate() {
            line = line.push(self.query_input(query, label, QueryField::Number(at), number));
        }
        line.wrap().into()
    }

    fn query_test<'a>(
        &'a self,
        query: &Query,
        at: usize,
        test: &QueryTest,
    ) -> Element<'a, Message> {
        let part = move |part| QueryField::Test(at, part);
        let value = |held: visual::graph::Float| held.get().to_string();
        let mut line = row![container(text(title(test.what)).size(12)).width(INPUT)]
            .spacing(8)
            .align_y(iced::alignment::Vertical::Bottom);
        if !matches!(test.what, Measure::Free | Measure::Project) {
            let from = FROM.get(usize::from(test.from_target));
            let pick = move |word| say(QueryMsg::Set(part(TestPart::From), word));
            let now = from.map_or("asker", |held| *held);
            line = line.push(words("From", FROM.to_vec(), now, pick));
        } else {
            // The place of the list is kept, so the fields of all tests line up.
            line = line.push(space::horizontal().width(INPUT));
        }
        let (low, high) = (part(TestPart::Low), part(TestPart::High));
        line = match test.what {
            Measure::Free => line.push(self.query_input(query, "Radius", low, value(test.low))),
            Measure::Visible => line
                .push(self.query_input(query, "Point height", low, value(test.low)))
                .push(self.query_input(query, "Viewer height", high, value(test.high))),
            Measure::Project => line,
            Measure::Distance | Measure::Height | Measure::Path => {
                let weight = part(TestPart::Weight);
                let pick = move |word| say(QueryMsg::Set(part(TestPart::Curve), word));
                line.push(self.query_input(query, "At least", low, value(test.low)))
                    .push(self.query_input(query, "At most", high, value(test.high)))
                    .push(self.query_input(query, "Weight", weight, value(test.weight)))
                    .push(words("Scores", CURVES.to_vec(), test.curve.word(), pick))
            }
        };
        let earlier = (at > 0).then(|| say(QueryMsg::Shift(at, true)));
        let later = (at + 1 < query.tests.len()).then(|| say(QueryMsg::Shift(at, false)));
        let delete = action("Delete test", Some(say(QueryMsg::Remove(at))));
        let tools = uniform([action("Earlier", earlier), action("Later", later), delete]);
        line.push(tools).wrap().into()
    }

    fn query_keeps<'a>(&'a self, query: &Query) -> Element<'a, Message> {
        let pick = |word| say(QueryMsg::Set(QueryField::Pick, word));
        let mut line = row![words("Keep", PICKS.to_vec(), query.pick.word(), pick)]
            .spacing(8)
            .align_y(iced::alignment::Vertical::Bottom);
        if let Some(amount) = query.pick.amount() {
            let label = if query.pick.word() == "top" {
                "How many"
            } else {
                "Best percent"
            };
            let amount = amount.to_string();
            line = line.push(self.query_input(query, label, QueryField::Amount, amount));
        }
        line.wrap().into()
    }
}
