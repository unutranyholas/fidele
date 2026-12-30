//! A diagram's SVG as the server draws it, made ready for a renderer that knows no CSS variables.

use super::doc::{Anchor, DiagramLink};
use gpui_kit::{Bounds, Size};
use std::collections::HashMap;

/// Colours and letters of a diagram.
#[derive(Clone, Debug, PartialEq)]
pub struct Ink {
    pub background: String,
    pub foreground: String,
    pub muted: String,
    pub surface: String,
    pub surface_alt: String,
    pub border: String,
    pub accent: String,
    pub broken: String,
    pub font: String,
    pub code_font: String,
}

const RADIUS: &str = "6";

impl Ink {
    fn value(&self, name: &str) -> Option<String> {
        // Without quotes no word of a name may begin with a digit.
        let quoted = |family: &str| format!("'{family}'");

        Some(match name {
            "--pele-bg" => self.background.clone(),
            "--pele-fg" => self.foreground.clone(),
            "--pele-muted" | "--pele-line" => self.muted.clone(),
            "--pele-surface" => self.surface.clone(),
            "--pele-surface-alt" => self.surface_alt.clone(),
            "--pele-border" => self.border.clone(),
            "--pele-accent" => self.accent.clone(),
            "--pele-font" => quoted(&self.font),
            "--pele-font-mono" => quoted(&self.code_font),
            "--pele-radius" => RADIUS.to_owned(),
            _ => return None,
        })
    }
}

/// A part of a diagram that leads to code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// Of its element in the picture.
    pub id: String,
    pub href: String,
    pub label: String,
}

/// The picture in these colours, and its links in the order they are in it.
pub fn painted(svg: &str, ink: &Ink, links: &HashMap<String, DiagramLink>) -> (String, Vec<Node>) {
    let (svg, own) = without_root_style(svg);
    let value = |name: &str| own.get(name).cloned().or_else(|| ink.value(name));
    let svg = straight_corners(&mixed(&filled(&svg, &value)));

    with_links(&svg, ink, links)
}

/// The same picture with only this part of it in sight, drawn at this size. Its ground is opaque: between pixels of the
/// screen, what is transparent gives grey edges to what is drawn.
pub fn framed(svg: &str, part: Bounds<f32>, size: Size<f32>, ground: &str) -> String {
    let (root, rest) = svg.split_at(svg.find('>').unwrap_or_default());
    let root = ["viewBox", "width", "height"].iter().fold(root.to_owned(), |root, name| without(&root, name));
    let rest = rest.strip_prefix('>').unwrap_or(rest);
    let (x, y) = (part.origin.x, part.origin.y);
    let Size { width, height } = part.size;
    let ground = format!(r#"<rect x="{x}" y="{y}" width="{width}" height="{height}" fill="{ground}"/>"#);

    let view =
        format!(r#"viewBox="{x} {y} {width} {height}" width="{}" height="{}""#, size.width, size.height);

    format!("{root} {view}>{ground}{rest}")
}

fn without(element: &str, attribute: &str) -> String {
    let start = format!(" {attribute}=\"");

    let parts =
        element.split_once(&start).and_then(|(before, after)| Some((before, after.split_once('"')?.1)));

    parts.map_or_else(|| element.to_owned(), |(before, after)| format!("{before}{after}"))
}

/// Takes the root's style away: it has the picture's own names for the variables, and the letters.
fn without_root_style(svg: &str) -> (String, HashMap<String, String>) {
    let whole = || (svg.to_owned(), HashMap::new());
    let (root, inside) = svg.split_at(svg.find('>').unwrap_or_default());

    let Some((before, rest)) = root.split_once(" style=\"") else {
        return whole();
    };

    let Some((style, after)) = rest.split_once('"') else {
        return whole();
    };

    let own: HashMap<String, String> =
        style.split(';').filter_map(|each| each.split_once(':')).map(|(a, b)| (a.into(), b.into())).collect();

    let size = own.get("font").and_then(|font| font.split_once("px")).map_or("12", |(size, _)| size);
    let letters = format!(" font-family=\"var(--pele-font)\" font-size=\"{size}\"");

    (format!("{before}{letters}{after}{inside}"), own)
}

/// Puts values in the place of `var(--name, otherwise)`, also inside other values.
fn filled(text: &str, value: &impl Fn(&str) -> Option<String>) -> String {
    let mut filled = String::with_capacity(text.len());
    let mut rest = text;

    while let Some((before, after)) = rest.split_once("var(") {
        let (inside, after) = after.split_at(closing(after));
        let (name, otherwise) = inside.split_once(',').unwrap_or((inside, ""));
        filled.push_str(before);

        filled.push_str(&match value(name.trim()) {
            Some(found) => self::filled(&found, value),
            None => self::filled(otherwise, value),
        });

        rest = after.strip_prefix(')').unwrap_or_default();
    }

    filled.push_str(rest);
    filled
}

/// Where the bracket opened before this text closes.
fn closing(text: &str) -> usize {
    let mut depth = 0;

    for (at, letter) in text.char_indices() {
        match letter {
            '(' => depth += 1,
            ')' if depth == 0 => return at,
            ')' => depth -= 1,
            _ => {}
        }
    }

    text.len()
}

/// A colour mixed with nothing is the same one, seen through.
fn mixed(svg: &str) -> String {
    let mut mixed = String::with_capacity(svg.len());
    let mut rest = svg;

    while let Some((before, after)) = rest.split_once("color-mix(in srgb,") {
        let (inside, after) = after.split_at(closing(after));
        let (color, share) = inside.split_once(' ').unwrap_or((inside, "100%"));
        let share = share.split('%').next().and_then(|share| share.parse::<f32>().ok()).unwrap_or(100.);
        mixed.push_str(before);
        mixed.push_str(&format!("{color}{:02x}", (share * 2.55).round() as u8));
        rest = after.strip_prefix(')').unwrap_or_default();
    }

    mixed.push_str(rest);
    mixed
}

/// Corners are rounded by an attribute, not by a style.
fn straight_corners(svg: &str) -> String {
    svg.replace(&format!("style=\"rx:{RADIUS}\""), &format!("rx=\"{RADIUS}\""))
}

/// Names the elements of links, and strikes out those whose code is gone.
fn with_links(svg: &str, ink: &Ink, links: &HashMap<String, DiagramLink>) -> (String, Vec<Node>) {
    const START: &str = "<a href=\"code:";
    let mut pieces = svg.split(START);
    let mut drawn = pieces.next().unwrap_or_default().to_owned();
    let mut nodes = Vec::new();

    for (index, piece) in pieces.enumerate() {
        let (inside, after) = piece.split_once("</a>").unwrap_or((piece, ""));
        let (path, content) = inside.split_once('"').unwrap_or((inside, ""));
        let id = format!("link-{index}");
        let href = unescaped(&format!("code:{path}"));

        let content = match links.get(&href) {
            Some(DiagramLink { anchor: Anchor::Found { .. }, .. }) => content.to_owned(),
            _ => content
                .replace("<text", &format!("<text fill=\"{}\" text-decoration=\"line-through\"", ink.broken)),
        };

        drawn.push_str(&format!("<a id=\"{id}\" href=\"code:{path}\"{content}</a>{after}"));
        nodes.push(Node { id, href, label: words(&content) });
    }

    (drawn, nodes)
}

/// What is written in a piece of the picture.
fn words(svg: &str) -> String {
    let pieces = svg.split('<').filter_map(|piece| piece.split_once('>')).map(|(_, text)| text);
    unescaped(&pieces.filter(|text| !text.trim().is_empty()).collect::<Vec<_>>().join(" "))
}

fn unescaped(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::{Ink, Node, framed, painted};
    use crate::docs::doc::{Anchor, DiagramLink};
    use gpui_kit::{Bounds, point, size};
    use std::collections::HashMap;

    fn ink() -> Ink {
        Ink {
            background: "#000000".into(),
            foreground: "#111111".into(),
            muted: "#222222".into(),
            surface: "#333333".into(),
            surface_alt: "#444444".into(),
            border: "#555555".into(),
            accent: "#666666".into(),
            broken: "#777777".into(),
            font: "Source Sans 3".into(),
            code_font: "Mono".into(),
        }
    }

    const ROOT: &str = concat!(
        r#"<svg viewBox="0 0 9 9" style="max-width:100%;--_bg:var(--pele-bg,#fff);--_a:var(--pele-surface-alt,#e6e6e6);"#,
        r#"--_r:var(--pele-radius,4px);font:14px sans-serif" fill="var(--pele-fg,#000)">"#,
    );

    fn painted_inside(inside: &str) -> String {
        painted(&format!("{ROOT}{inside}</svg>"), &ink(), &HashMap::new()).0
    }

    #[test]
    fn variables_become_colours_and_letters() {
        assert_eq!(
            painted_inside(r#"<rect fill="var(--_a)" stroke="var(--_bg)" style="rx:var(--_r)"/>"#),
            concat!(
                r##"<svg viewBox="0 0 9 9" font-family="'Source Sans 3'" font-size="14" fill="#111111">"##,
                r##"<rect fill="#444444" stroke="#000000" rx="6"/></svg>"##,
            )
        );
        assert!(
            painted_inside(r#"<g font-weight="var(--pele-heading-weight,bold)"/>"#).contains(r#""bold""#)
        );
        assert!(
            painted_inside(r#"<g fill="color-mix(in srgb,var(--_a) 50%,var(--_bg))"/>"#)
                .contains(r##"fill="#44444480""##)
        );
    }

    #[test]
    fn links_have_names_and_broken_ones_are_struck_out() {
        let link =
            |path: &str| format!(r#"<a href="code:{path}" rel="x"><rect/><text x="1">A &amp; b</text></a>"#);

        let found = DiagramLink { path: "a.ts".into(), anchor: Anchor::Found { lines: (3, 3) } };
        let links = HashMap::from([("code:a.ts#x < 1".to_owned(), found)]);
        let svg = format!("{ROOT}{}<g/>{}</svg>", link("a.ts#x &lt; 1"), link("b.ts"));
        let (svg, nodes) = painted(&svg, &ink(), &links);
        let node = |id: &str, href: &str| Node { id: id.into(), href: href.into(), label: "A & b".into() };

        assert_eq!(nodes, [node("link-0", "code:a.ts#x < 1"), node("link-1", "code:b.ts")]);
        assert!(svg.contains(r#"<a id="link-0" href="code:a.ts#x &lt; 1" rel="x"><rect/><text x="1">"#));
        assert!(
            svg.contains(r##"<g/><a id="link-1" href="code:b.ts" rel="x"><rect/><text fill="#777777" "##)
        );
    }

    #[test]
    fn a_part_takes_the_place_of_the_whole() {
        let part = Bounds::new(point(1.5, 2.), size(4., 3.));

        assert_eq!(
            framed(
                r#"<svg class="a" viewBox="0 0 9 8" width="9" height="8" fill="b"><g width="9"/></svg>"#,
                part,
                size(40., 30.),
                "#000000",
            ),
            concat!(
                r#"<svg class="a" fill="b" viewBox="1.5 2 4 3" width="40" height="30">"#,
                r##"<rect x="1.5" y="2" width="4" height="3" fill="#000000"/><g width="9"/></svg>"##,
            ),
        );
    }
}
