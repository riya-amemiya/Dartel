use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FontFeature {
    pub tag: [u8; 4],
    pub value: u16,
}

impl FontFeature {
    #[must_use]
    pub fn new(tag: [u8; 4], value: u16) -> Option<FontFeature> {
        tag.iter()
            .all(u8::is_ascii_alphanumeric)
            .then_some(FontFeature { tag, value })
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<FontFeature> {
        let (name, value) = match (text.strip_prefix('-'), text.split_once('=')) {
            (Some(name), _) => (name, 0),
            (None, Some((name, value))) => (name, value.parse().ok()?),
            (None, None) => (text, 1),
        };
        FontFeature::new(name.as_bytes().try_into().ok()?, value)
    }

    #[must_use]
    pub fn name(&self) -> String {
        self.tag.iter().copied().map(char::from).collect()
    }
}

impl fmt::Display for FontFeature {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.name(), self.value) {
            (name, 0) => write!(formatter, "-{name}"),
            (name, 1) => write!(formatter, "{name}"),
            (name, value) => write!(formatter, "{name}={value}"),
        }
    }
}
