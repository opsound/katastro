//! SGF decoding, import normalization, and export.
use super::*;
use sgf_parse::{SgfProp, go::Prop};
/// Far beyond any played game. The SGF library frees its nested nodes recursively,
/// so a longer line could overflow a worker's stack and end the whole app.
const MAX_LINE: usize = 5_000;
/// Longest line of nodes, ignoring punctuation inside property values.
fn longest_line(sgf: &str) -> usize {
    let (mut depth, mut longest) = (0, 0);
    let mut forks = Vec::new();
    let mut bytes = sgf.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'[' => {
                while let Some(byte) = bytes.next() {
                    match byte {
                        b'\\' => _ = bytes.next(),
                        b']' => break,
                        _ => {}
                    }
                }
            }
            b'(' => forks.push(depth),
            b')' => depth = forks.pop().unwrap_or(depth),
            b';' => {
                depth += 1;
                longest = longest.max(depth);
            }
            _ => {}
        }
    }
    longest
}
pub fn normalize_rules(rules: &str) -> String {
    let lower = rules.to_ascii_lowercase();
    if lower.contains("jap") {
        "japanese"
    } else if lower.contains("kor") {
        "korean"
    } else if lower.contains("aga") {
        "aga"
    } else if lower.contains("zealand") || lower == "nz" {
        "new-zealand"
    } else {
        "chinese"
    }
    .into()
}
/// Fox writes hundredths of a point, or of a stone under area counting. Convert the
/// same encodings as KataGo's importer under any rules. Zero, handicap komi, unknown
/// values and values already in points (including reimported exports) pass through.
fn fox_komi(encoded: f64) -> f64 {
    match encoded {
        175.0 => 3.5,
        225.0 | 450.0 => 4.5,
        275.0 | 550.0 => 5.5,
        325.0 | 650.0 => 6.5,
        350.0 | 700.0 => 7.0,
        375.0 | 750.0 => 7.5,
        points => points,
    }
}
impl Document {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::parse_with_source_komi(bytes).map(|(doc, _)| doc)
    }
    /// Keep the source komi available for recovering reviews saved by older imports.
    pub(crate) fn parse_with_source_komi(bytes: &[u8]) -> Result<(Self, f64)> {
        let text = match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => {
                let label = bytes.windows(3).position(|b| b == b"CA[").and_then(|i| {
                    bytes[i + 3..]
                        .iter()
                        .position(|b| *b == b']')
                        .map(|len| &bytes[i + 3..i + 3 + len])
                });
                let encoding = label
                    .and_then(encoding_rs::Encoding::for_label)
                    .unwrap_or(encoding_rs::WINDOWS_1252);
                let (text, _, errors) = encoding.decode(bytes);
                if errors {
                    return Err("Could not decode the SGF character encoding".into());
                }
                text.into_owned()
            }
        };
        if longest_line(&text) > MAX_LINE {
            return Err(format!("Games longer than {MAX_LINE} moves are not supported").into());
        }
        let mut roots = sgf_parse::go::parse(&text)?;
        let (Some(root), None) = (roots.pop(), roots.pop()) else {
            return Err("Open a single-game SGF; collections are not supported yet".into());
        };
        let size = match root.get_property("SZ") {
            Some(Prop::SZ((x, y))) if x == y => *x as usize,
            None => 19,
            _ => return Err("Only square Go boards are supported".into()),
        };
        if !(2..=19).contains(&size) {
            return Err("Supported board sizes are 2 through 19".into());
        }
        let mut doc = Self {
            size,
            ..Default::default()
        };
        // Fox can emit duplicate AP properties in either order. Inspect parsed
        // root properties so comments and other applications cannot trigger this.
        let fox = root.properties.iter().any(|prop| {
            prop.identifier() == "AP"
                && unescape_values(&prop.to_string()).iter().any(|value| {
                    value
                        .split(':')
                        .next()
                        .is_some_and(|name| name.eq_ignore_ascii_case("foxwq"))
                })
        });
        // Number nodes depth first with every main line before its variations.
        let mut pending = vec![(root, None)];
        while let Some((source, parent)) = pending.pop() {
            let id = doc.nodes.len();
            doc.nodes
                .push(import_node(&source.properties, parent, size)?);
            if let Some(parent) = parent {
                doc.nodes[parent].children.push(id);
            }
            pending.extend(source.children.into_iter().rev().map(|c| (c, Some(id))));
        }
        doc.nodes[0].props.insert("CA".into(), vec!["UTF-8".into()]);
        doc.rules = normalize_rules(doc.nodes[0].property("RU").unwrap_or("Chinese"));
        doc.komi = doc.nodes[0].property("KM").unwrap_or("7.5").parse()?;
        let source_komi = doc.komi;
        if fox {
            doc.komi = fox_komi(source_komi);
            if doc.komi != source_komi {
                doc.nodes[0]
                    .props
                    .insert("KM".into(), vec![doc.komi.to_string()]);
            }
        }
        if !doc.komi.is_finite() || doc.komi.abs() > 400.0 || (doc.komi * 2.0).fract() != 0.0 {
            return Err("Komi must be a half-integer between -400 and 400".into());
        }
        let mut current = 0;
        loop {
            doc.mainline.push(current);
            if let Some(child) = doc.nodes[current].children.first() {
                current = *child;
            } else {
                break;
            }
        }
        doc.validate_tree()?;
        Ok((doc, source_komi))
    }
    pub fn to_sgf(&self) -> String {
        enum Step {
            Node(NodeId),
            Variation(NodeId),
            Close,
        }
        let mut sgf = String::new();
        let mut pending = vec![Step::Variation(0)];
        while let Some(step) = pending.pop() {
            match step {
                Step::Variation(id) => {
                    sgf.push('(');
                    pending.extend([Step::Close, Step::Node(id)]);
                }
                Step::Close => sgf.push(')'),
                Step::Node(id) => {
                    sgf.push(';');
                    for (key, values) in &self.nodes[id].props {
                        sgf.push_str(&Prop::new(key.clone(), values.clone()).to_string());
                    }
                    let children: Vec<_> = self.ordered_children(id).collect();
                    if let [child] = children[..] {
                        pending.push(Step::Node(child));
                    } else {
                        pending.extend(children.into_iter().rev().map(Step::Variation));
                    }
                }
            }
        }
        sgf
    }
}
fn import_node(source: &[Prop], parent: Option<NodeId>, size: usize) -> Result<Node> {
    let mut node = Node {
        parent,
        ..Default::default()
    };
    for prop in source {
        let key = prop.identifier();
        if matches!(prop, Prop::Invalid(_, _))
            && matches!(
                key.as_str(),
                "B" | "W" | "SZ" | "KM" | "AB" | "AW" | "AE" | "PL"
            )
        {
            return Err(format!("Invalid SGF property {key}").into());
        }
        let mut values = unescape_values(&prop.to_string());
        if matches!(key.as_str(), "AB" | "AW" | "AE") {
            values.sort();
        }
        if key == "B" || key == "W" {
            if node.played.is_some() {
                return Err("An SGF node cannot contain two moves".into());
            }
            node.played = Some(Move {
                color: if key == "B" {
                    Color::Black
                } else {
                    Color::White
                },
                point: Point::parse(values.first().ok_or("Missing move")?, size)?,
            });
        }
        node.props.insert(key, values);
    }
    Ok(node)
}
fn unescape_values(property: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut chars = property.chars();
    while let Some(c) = chars.next() {
        if c != '[' {
            continue;
        }
        let mut value = String::new();
        while let Some(c) = chars.next() {
            if c == ']' {
                break;
            }
            if c == '\\' {
                if let Some(next) = chars.next()
                    && next != '\n'
                    && next != '\r'
                {
                    value.push(next);
                }
            } else {
                value.push(c);
            }
        }
        values.push(value);
    }
    values
}
