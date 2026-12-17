//! Types of values that travel through pins, and typed literal data.

/// What a pin carries. Execution orders effects; the rest is data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueType {
    Execution,
    Float,
    Integer,
    Boolean,
    Text,
}

impl ValueType {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Execution => "exec",
            Self::Float => "f32",
            Self::Integer => "i64",
            Self::Boolean => "bool",
            Self::Text => "String",
        }
    }

    /// The data type of this pin. Execution is not data.
    pub const fn data(self) -> Option<DataType> {
        match self {
            Self::Execution => None,
            Self::Float => Some(DataType::Float),
            Self::Integer => Some(DataType::Integer),
            Self::Boolean => Some(DataType::Boolean),
            Self::Text => Some(DataType::Text),
        }
    }
}

/// The type of a variable, parameter, result or literal.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub enum DataType {
    Float,
    #[default]
    Integer,
    Boolean,
    Text,
}

impl DataType {
    pub const ALL: [Self; 4] = [Self::Float, Self::Integer, Self::Boolean, Self::Text];

    pub const fn value(self) -> ValueType {
        match self {
            Self::Float => ValueType::Float,
            Self::Integer => ValueType::Integer,
            Self::Boolean => ValueType::Boolean,
            Self::Text => ValueType::Text,
        }
    }

    pub const fn label(self) -> &'static str {
        self.value().label()
    }
}

impl std::fmt::Display for DataType {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.label())
    }
}

/// A finite `f32`, compared and stored by its bits so that equal values
/// serialize to equal bytes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Float(u32);

impl Float {
    /// `None` for NaN and the infinities, which no document holds.
    pub fn new(value: f32) -> Option<Self> {
        value.is_finite().then_some(Self(value.to_bits()))
    }

    pub const fn get(self) -> f32 {
        f32::from_bits(self.0)
    }
}

/// Longest admitted text literal, in characters.
pub const MAX_TEXT: usize = 4_096;

/// A constant of one data type. It is authoring data, never evaluated here.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Literal {
    Float(Float),
    Integer(i64),
    Boolean(bool),
    Text(Box<str>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiteralError {
    Float,
    Integer,
    Boolean,
    TextTooLong,
}

impl LiteralError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Float => "Enter a finite number, such as 1.5.",
            Self::Integer => "Enter a whole number within the i64 range.",
            Self::Boolean => "Enter true or false.",
            Self::TextTooLong => "Text values are limited to 4096 characters.",
        }
    }
}

impl Literal {
    pub fn default_of(ty: DataType) -> Self {
        match ty {
            DataType::Float => Self::Float(Float::default()),
            DataType::Integer => Self::Integer(0),
            DataType::Boolean => Self::Boolean(false),
            DataType::Text => Self::Text(Box::default()),
        }
    }

    pub const fn data_type(&self) -> DataType {
        match self {
            Self::Float(_) => DataType::Float,
            Self::Integer(_) => DataType::Integer,
            Self::Boolean(_) => DataType::Boolean,
            Self::Text(_) => DataType::Text,
        }
    }

    /// Read a value of `ty` as typed at an editing boundary or stored in a
    /// document. Text is taken verbatim; the other types ignore outer spaces.
    pub fn parse(ty: DataType, text: &str) -> Result<Self, LiteralError> {
        match ty {
            DataType::Float => text
                .trim()
                .parse()
                .ok()
                .and_then(Float::new)
                .map(Self::Float)
                .ok_or(LiteralError::Float),
            DataType::Integer => text
                .trim()
                .parse()
                .map(Self::Integer)
                .map_err(|_| LiteralError::Integer),
            DataType::Boolean => text
                .trim()
                .parse()
                .map(Self::Boolean)
                .map_err(|_| LiteralError::Boolean),
            DataType::Text if text.chars().count() <= MAX_TEXT => Ok(Self::Text(text.into())),
            DataType::Text => Err(LiteralError::TextTooLong),
        }
    }

    /// The text that [`Literal::parse`] reads back as this same value.
    pub fn text(&self) -> String {
        match self {
            Self::Float(value) => value.get().to_string(),
            Self::Integer(value) => value.to_string(),
            Self::Boolean(value) => value.to_string(),
            Self::Text(value) => String::from(&**value),
        }
    }
}
