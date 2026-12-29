//! The Input Map of Project Settings as it is being edited: actions, their dead
//! zone and their events. Nothing is written until the dialog is saved.

use builder::{InputAction, InputEvent, action_name};

/// One action of the dialog, with what is typed for its dead zone.
#[derive(Clone, Debug)]
pub struct Row {
    action: InputAction,
    deadzone: String,
}

impl Row {
    fn of(action: InputAction) -> Self {
        Self {
            deadzone: action.deadzone.to_string(),
            action,
        }
    }

    pub const fn action(&self) -> &InputAction {
        &self.action
    }

    pub fn deadzone(&self) -> &str {
        &self.deadzone
    }
}

#[derive(Clone, Debug, Default)]
pub struct Panel {
    rows: Vec<Row>,
    name: String,
    /// The action the next key or mouse button is bound to.
    listening: Option<usize>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    /// What is typed for a new action.
    Name(String),
    Add,
    Remove(usize),
    Deadzone(usize, String),
    Listen(usize),
    Stop,
    /// Bind what was pressed or picked to an action.
    Bind(usize, InputEvent),
    Unbind(usize, usize),
}

impl Panel {
    pub fn of(actions: &[InputAction]) -> Self {
        Self {
            rows: actions.iter().cloned().map(Row::of).collect(),
            ..Self::default()
        }
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub const fn listening(&self) -> Option<usize> {
        self.listening
    }

    /// The actions as they are to be written, or what is wrong with them.
    pub fn actions(&self) -> Result<Vec<InputAction>, String> {
        self.rows
            .iter()
            .map(|row| {
                let mut action = row.action.clone();
                if action.editable() {
                    let typed = row.deadzone.trim().parse::<f64>().ok();
                    let held = typed.filter(|held| (0.0..=1.0).contains(held));
                    action.deadzone = held.ok_or_else(|| {
                        let name = action.name.as_str();
                        ["The dead zone of ", name, " is a number from 0 to 1"].concat()
                    })?;
                }
                Ok(action)
            })
            .collect()
    }

    fn row(&mut self, at: usize) -> Option<&mut Row> {
        self.rows.get_mut(at).filter(|row| row.action.editable())
    }

    fn add(&mut self) -> Result<(), String> {
        let name = self.name.trim();
        action_name(name)?;
        if self.rows.iter().any(|row| row.action.name == name) {
            return Err(["There is already an action called ", name].concat());
        }
        self.rows.push(Row::of(InputAction::new(name)));
        self.name.clear();
        Ok(())
    }

    pub fn apply(&mut self, message: Msg) -> Result<(), String> {
        match message {
            Msg::Name(name) => self.name = name,
            Msg::Add => return self.add(),
            Msg::Remove(at) => {
                self.listening = None;
                if at < self.rows.len() {
                    self.rows.remove(at);
                }
            }
            Msg::Deadzone(at, typed) => {
                if let Some(row) = self.row(at) {
                    row.deadzone = typed;
                }
            }
            Msg::Listen(at) => self.listening = self.row(at).is_some().then_some(at),
            Msg::Stop => self.listening = None,
            Msg::Bind(at, event) => {
                self.listening = None;
                if let Some(row) = self.row(at) {
                    return row.action.bind(event);
                }
            }
            Msg::Unbind(at, binding) => {
                if let Some(row) = self.row(at)
                    && binding < row.action.events.len()
                {
                    row.action.events.remove(binding);
                }
            }
        }
        Ok(())
    }
}
