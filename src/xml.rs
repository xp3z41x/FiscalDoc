use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};
use roxmltree::Node;

pub fn decode(bytes: &[u8]) -> String {
    if let Some((encoding, bom)) = Encoding::for_bom(bytes) {
        return encoding.decode_without_bom_handling(&bytes[bom..]).0.into_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    let encoding = declared_encoding(bytes).unwrap_or(UTF_8);
    encoding
        .decode_without_bom_handling_and_without_replacement(bytes)
        .unwrap_or_else(|| WINDOWS_1252.decode_without_bom_handling(bytes).0)
        .into_owned()
}

fn declared_encoding(bytes: &[u8]) -> Option<&'static Encoding> {
    let head = &bytes[..bytes.len().min(200)];
    let head = String::from_utf8_lossy(head);
    let declaration = head.trim_start().strip_prefix("<?xml")?.split("?>").next()?;
    let value = declaration.split_once("encoding")?.1.trim_start().strip_prefix('=')?.trim_start();
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let label = value.strip_prefix(quote)?.split(quote).next()?;
    Encoding::for_label(label.as_bytes()).map(Encoding::output_encoding)
}

#[derive(Clone, Copy)]
pub struct Element<'a>(Option<Node<'a, 'a>>);

impl<'a> Element<'a> {
    pub fn new(node: Node<'a, 'a>) -> Self {
        Self(Some(node))
    }

    pub fn exists(&self) -> bool {
        self.0.is_some()
    }

    pub fn name(&self) -> &'a str {
        self.0.map_or("", |node| node.tag_name().name())
    }

    pub fn namespace(&self) -> &'a str {
        self.0.and_then(|node| node.tag_name().namespace()).unwrap_or("")
    }

    pub fn at(&self, path: &str) -> Self {
        path.split('/').fold(*self, |parent, name| {
            Self(parent.children().find(|child| child.name() == name).and_then(|child| child.0))
        })
    }

    pub fn first_of(&self, paths: &[&str]) -> Self {
        paths.iter().map(|path| self.at(path)).find(Self::exists).unwrap_or(Self(None))
    }

    pub fn children(&self) -> impl Iterator<Item = Self> + use<'a> {
        self.0.into_iter().flat_map(|node| node.children()).filter(Node::is_element).map(Self::new)
    }

    pub fn parent(&self) -> Self {
        Self(self.0.and_then(|node| node.parent_element()))
    }

    pub fn descendants(&self) -> impl Iterator<Item = Self> + use<'a> {
        self.0.into_iter().flat_map(|node| node.descendants()).filter(Node::is_element).map(Self::new)
    }

    pub fn all<'n>(&self, name: &'n str) -> impl Iterator<Item = Self> + use<'a, 'n> {
        self.children().filter(move |child| child.name() == name)
    }

    pub fn value(&self) -> &'a str {
        self.0.and_then(|node| node.text()).unwrap_or("").trim()
    }

    pub fn text(&self, path: &str) -> &'a str {
        self.at(path).value()
    }

    pub fn first_text(&self, paths: &[&str]) -> &'a str {
        paths.iter().map(|path| self.text(path)).find(|text| !text.is_empty()).unwrap_or("")
    }

    pub fn attribute(&self, name: &str) -> &'a str {
        self.0.and_then(|node| node.attribute(name)).unwrap_or("").trim()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_by_declaration_bom_and_content() {
        assert!(decode(b"<?xml version='1.0' encoding='ISO-8859-1'?><a>\xe7</a>").contains('ç'));
        assert!(decode(b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><a>\xe7</a>").contains('ç'));
        assert!(decode(b"\r\n<?xml version='1.0' encoding='IBM866'?><a>\x80</a>").contains('А'));
        assert!(decode("<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a>ç</a>".as_bytes()).contains('ç'));
        assert_eq!(decode("\u{feff}<a>ç</a>".as_bytes()), "<a>ç</a>");
        assert_eq!(decode(b"\xff\xfe<\0a\0/\0>\0"), "<a/>");
        assert_eq!(decode(b""), "");
        assert!(decode("<?xml version=\"1.0\" encoding=\"utf-16\"?><a>ç</a>".as_bytes()).contains('ç'));
        assert!(decode("<?xml version=\"1.0\" encoding=“UTF-8”?><a>ç</a>".as_bytes()).contains('ç'));
    }

    #[test]
    fn missing_elements_read_as_empty() {
        let doc = roxmltree::Document::parse("<a><b><c x='1'> v </c></b><b/></a>").unwrap();
        let root = Element::new(doc.root_element());
        assert_eq!(root.text("b/c"), "v");
        assert_eq!(root.at("b/c").attribute("x"), "1");
        assert_eq!(root.text("b/z/c"), "");
        assert!(!root.at("z").exists());
        assert_eq!(root.all("b").count(), 2);
        assert_eq!(root.first_text(&["z", "b/c"]), "v");
    }
}
