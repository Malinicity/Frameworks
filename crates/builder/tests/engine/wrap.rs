//! One node of the language as a method a script can call.

use crate::support::{Fixture, Function, Made, Outcome, port};
use visual::graph::{
    DAMAGED, DataType, Kind, Literal, MISSING, NEWER, NodeId, Pin, Service, SymbolId, ValueType,
};

/// A method that does what `kind` does with what it is given, where `fixed`
/// says what it is given instead for the inputs nobody outside can give.
pub struct Wrap<'f> {
    pub fixture: &'f mut Fixture,
    pub of: SymbolId,
}

impl Wrap<'_> {
    fn values(&self, kind: Kind, gives: bool) -> Made<Vec<(Pin, DataType)>> {
        let contract = self.fixture.authoring.symbols().contract(kind, |_| None);
        let contract = contract.ok_or("no contract")?;
        let pins = if gives {
            contract.outputs()
        } else {
            contract.inputs()
        };
        let data = pins.iter().filter_map(|spec| match spec.ty {
            ValueType::Data(ty) => Some((spec.pin, ty)),
            _ => None,
        });
        Ok(data.collect())
    }

    /// The Return that says whether the node did it and what it gave.
    fn ends(
        &mut self,
        body: &mut Function,
        (node, told): (NodeId, bool),
        given: &[(Pin, DataType)],
    ) -> Outcome {
        let (graph, fixture) = (body.graph, &mut self.fixture);
        let misses = fixture
            .authoring
            .session(graph)
            .and_then(|held| held.graph().node(node)?.output_type(Pin::False));
        let mut ways = vec![(Pin::Next, None)];
        let (yes, no) = (Literal::Boolean(true), Literal::Boolean(false));
        if misses.is_some() {
            ways = vec![(Pin::Next, Some(yes)), (Pin::False, Some(no))];
        }
        if told {
            let each = [Pin::Next, MISSING, DAMAGED, NEWER].into_iter().zip(0..);
            ways = each
                .map(|(way, at)| (way, Some(Literal::Integer(at))))
                .collect();
        }
        for (way, said) in ways {
            let ret = fixture.returns(body)?;
            let mut first = 0;
            if let Some(said) = said {
                first = 1;
                let value = fixture.literal_in(graph, said)?;
                let out = fixture.port_of(body.id, false, 0)?;
                fixture.connect_in(graph, (value, Pin::Value), (ret, out))?;
            }
            for (at, (pin, _)) in given.iter().enumerate() {
                let out = fixture.port_of(body.id, false, at + first)?;
                fixture.connect_in(graph, (node, *pin), (ret, out))?;
            }
            fixture.connect_in(graph, (node, way), (ret, Pin::Enter))?;
        }
        Ok(())
    }

    pub fn add(
        &mut self,
        name: &str,
        kind: Kind,
        fixed: &[(Pin, Literal)],
    ) -> Made<(Function, NodeId)> {
        let takes = self.values(kind, false)?;
        let takes: Vec<_> = takes
            .into_iter()
            .filter(|(pin, _)| !fixed.iter().any(|(held, _)| held == pin))
            .collect();
        let gives = self.values(kind, true)?;
        let ports = |stem: &str, list: &[(Pin, DataType)]| -> Vec<_> {
            let each = list.iter().enumerate().map(|(at, (_, ty))| {
                let value = match ty {
                    DataType::Object(of) => Literal::Null(*of),
                    other => Literal::default_of(*other),
                };
                port(&[stem, &at.to_string()].concat(), value)
            });
            each.collect()
        };
        let mut outputs = ports("out", &gives);
        if matches!(kind, Kind::Service(service, _) if service.misses()) {
            outputs.insert(0, port("done", Literal::Boolean(false)));
        }
        let told = matches!(kind, Kind::Service(Service::Restore, _));
        if told {
            outputs.insert(0, port("way", Literal::Integer(0)));
        }
        let inputs = ports("in", &takes);
        let mut body = self.fixture.method(self.of, name, inputs, outputs)?;
        let graph = body.graph;
        let node = self.fixture.place_in(graph, kind)?;
        for (at, (pin, _)) in takes.iter().enumerate() {
            let given = self.fixture.port_of(body.id, true, at)?;
            self.fixture
                .connect_in(graph, (body.entry, given), (node, *pin))?;
        }
        for (pin, value) in fixed {
            let value = self.fixture.literal_in(graph, value.clone())?;
            self.fixture
                .connect_in(graph, (value, Pin::Value), (node, *pin))?;
        }
        self.fixture
            .connect_in(graph, (body.entry, Pin::Next), (node, Pin::Enter))?;
        self.ends(&mut body, (node, told), &gives)?;
        Ok((body, node))
    }
}
