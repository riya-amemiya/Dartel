const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

pub(crate) enum Node {
    Element(Element),
    Text(String),
    Other,
}

pub(crate) struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
}

impl Element {
    pub(crate) fn name(&self) -> &str {
        self.name
            .rsplit_once(':')
            .map_or(self.name.as_str(), |(_, local)| local)
    }

    pub(crate) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn text(&self) -> Option<&str> {
        match self.children.first() {
            Some(Node::Text(text)) => Some(text),
            _ => None,
        }
    }

    pub(crate) fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            _ => None,
        })
    }

    fn append(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(Node::Text(last)) = self.children.last_mut() {
            last.push_str(text);
        } else {
            self.children.push(Node::Text(text.to_owned()));
        }
    }
}

pub(crate) fn parse(text: &str) -> Option<Element> {
    let mut reader = Reader { text, at: 0 };
    reader.eat("\u{FEFF}");
    reader.misc()?;
    if reader.eat("<!DOCTYPE") {
        reader.doctype()?;
        reader.misc()?;
    }
    let root = reader.root()?;
    reader.misc()?;
    (reader.at == text.len()).then_some(root)
}

fn decode(raw: &str) -> Option<String> {
    let mut decoded = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find(['&', '\r']) {
        decoded.push_str(&rest[..at]);
        if let Some(after) = rest[at..].strip_prefix('\r') {
            decoded.push('\n');
            rest = after.strip_prefix('\n').unwrap_or(after);
            continue;
        }
        let (entity, after) = rest[at + 1..].split_once(';')?;
        decoded.push(match entity {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = match entity.strip_prefix("#x") {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => entity.strip_prefix('#')?.parse().ok()?,
                };
                char::from_u32(code).filter(|&c| c != '\0')?
            }
        });
        rest = after;
    }
    decoded.push_str(rest);
    Some(decoded)
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn eat(&mut self, prefix: &str) -> bool {
        let found = self.rest().starts_with(prefix);
        if found {
            self.at += prefix.len();
        }
        found
    }

    fn space(&mut self) -> bool {
        let rest = self.rest();
        let skipped = rest.len() - rest.trim_start_matches(SPACE).len();
        self.at += skipped;
        skipped > 0
    }

    fn until(&mut self, end: &str) -> Option<&'a str> {
        let rest = self.rest();
        let at = rest.find(end)?;
        self.at += at + end.len();
        Some(&rest[..at])
    }

    fn misc(&mut self) -> Option<()> {
        loop {
            self.space();
            if self.eat("<!--") {
                self.until("-->")?;
            } else if self.eat("<?") {
                self.until("?>")?;
            } else {
                return Some(());
            }
        }
    }

    fn doctype(&mut self) -> Option<()> {
        let mut depth = 0usize;
        let mut quote = None;
        for (at, c) in self.rest().char_indices() {
            match (quote, c) {
                (Some(open), _) if open == c => quote = None,
                (None, '"' | '\'') => quote = Some(c),
                (None, '[') => depth += 1,
                (None, ']') => depth = depth.checked_sub(1)?,
                (None, '>') if depth == 0 => {
                    self.at += at + 1;
                    return Some(());
                }
                _ => {}
            }
        }
        None
    }

    fn name(&mut self) -> Option<&'a str> {
        let rest = self.rest();
        let end = rest
            .find(|c: char| SPACE.contains(&c) || matches!(c, '/' | '>' | '=' | '<' | '"' | '\''))
            .unwrap_or(rest.len());
        let name = &rest[..end];
        if name.is_empty()
            || name.starts_with(|c: char| matches!(c, '!' | '?' | '-' | '.') || c.is_ascii_digit())
        {
            return None;
        }
        self.at += end;
        Some(name)
    }

    fn start(&mut self) -> Option<(Element, bool)> {
        let mut element = Element {
            name: self.name()?.to_owned(),
            attributes: Vec::new(),
            children: Vec::new(),
        };
        loop {
            let spaced = self.space();
            if self.eat("/>") {
                return Some((element, true));
            }
            if self.eat(">") {
                return Some((element, false));
            }
            if !spaced {
                return None;
            }
            let key = self.name()?.to_owned();
            self.space();
            if !self.eat("=") {
                return None;
            }
            self.space();
            let quote = if self.eat("\"") {
                "\""
            } else if self.eat("'") {
                "'"
            } else {
                return None;
            };
            let raw = self.until(quote)?;
            if raw.contains('<') || element.attribute(&key).is_some() {
                return None;
            }
            let value = decode(&raw.replace("\r\n", "\n").replace(['\t', '\r', '\n'], " "))?;
            element.attributes.push((key, value));
        }
    }

    fn root(&mut self) -> Option<Element> {
        let mut open: Vec<Element> = Vec::new();
        loop {
            let done = if self.eat("</") {
                let name = self.name()?;
                self.space();
                if !self.eat(">") {
                    return None;
                }
                let element = open.pop()?;
                if element.name != name {
                    return None;
                }
                Some(element)
            } else if self.eat("<!--") {
                self.until("-->")?;
                open.last_mut()?.children.push(Node::Other);
                None
            } else if self.eat("<![CDATA[") {
                let text = self.until("]]>")?;
                open.last_mut()?
                    .append(&text.replace("\r\n", "\n").replace('\r', "\n"));
                None
            } else if self.eat("<?") {
                self.until("?>")?;
                open.last_mut()?.children.push(Node::Other);
                None
            } else if self.eat("<") {
                let (element, empty) = self.start()?;
                if empty {
                    Some(element)
                } else {
                    open.push(element);
                    None
                }
            } else {
                let rest = self.rest();
                if rest.is_empty() {
                    return None;
                }
                let end = rest.find('<').unwrap_or(rest.len());
                self.at += end;
                open.last_mut()?.append(&decode(&rest[..end])?);
                None
            };
            if let Some(element) = done {
                match open.last_mut() {
                    Some(parent) => parent.children.push(Node::Element(element)),
                    None => return Some(element),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Node, parse};

    #[test]
    fn root_keeps_elements_text_and_attributes_in_order() {
        let root = parse(
            "<?xml version=\"1.0\"?>\n<!DOCTYPE fontconfig SYSTEM \"urn:fontconfig:fonts.dtd\">\n<!-- c -->\n<fontconfig>\n\t<dir prefix='xdg'>fonts</dir>\n\t<include ignore_missing=\"yes\">conf.d</include>\n\t<reset-dirs/>\n</fontconfig>\n",
        )
        .unwrap();
        assert_eq!(root.name(), "fontconfig");
        let parts: Vec<_> = root
            .elements()
            .map(|part| (part.name(), part.text()))
            .collect();
        assert_eq!(
            parts,
            [
                ("dir", Some("fonts")),
                ("include", Some("conf.d")),
                ("reset-dirs", None)
            ]
        );
        let dir = root.elements().next().unwrap();
        assert_eq!(dir.attribute("prefix"), Some("xdg"));
        assert_eq!(dir.attribute("salt"), None);
    }

    #[test]
    fn entities_cdata_and_line_ends_join_into_one_text() {
        let root = parse("<a>x &amp; &#x41;&#66;<![CDATA[<y>]]>\r\nz</a>").unwrap();
        assert_eq!(root.text(), Some("x & AB<y>\nz"));
    }

    #[test]
    fn attribute_whitespace_becomes_spaces() {
        let root = parse("<a b=\"1\t2\r\n3\"/>").unwrap();
        assert_eq!(root.attribute("b"), Some("1 2 3"));
    }

    #[test]
    fn comment_before_text_leaves_no_text() {
        let root = parse("<a><!-- c -->text</a>").unwrap();
        assert_eq!(root.text(), None);
        assert!(matches!(root.children.last(), Some(Node::Text(text)) if text == "text"));
    }

    #[test]
    fn prefixed_name_matches_by_its_local_part() {
        let root = parse("<a><its:rules/></a>").unwrap();
        assert_eq!(root.elements().next().unwrap().name(), "rules");
    }

    #[test]
    fn malformed_documents_are_refused() {
        for text in [
            "",
            "text",
            "<a>",
            "<a></b>",
            "<a b=c/>",
            "<a b='1' b='2'/>",
            "<a>&nbsp;</a>",
            "<a>&#0;</a>",
            "<a/><b/>",
            "<a/>text",
            "<a b='<'/>",
            "<a><!-- open</a>",
        ] {
            assert!(parse(text).is_none(), "{text:?}");
        }
    }
}
