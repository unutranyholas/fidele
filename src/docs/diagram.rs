//! A Mermaid diagram: laid out by the server, drawn here.

use super::doc::{Anchor, Diagram, DiagramLink};
use super::drawing::{Picture, Shown, asked_for, draw, fit_in, ink};
use super::picture::Node;
use super::problem_note;
use super::zoom::{Fit, MOVE, Part, STEP};
use crate::asked::Asked;
use crate::look::docs as look;
use crate::screen::{Area, Origin};
use crate::state::State;
use crate::windows::threads::{Places, frame_of};
use gpui_kit::component::ElementExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

pub struct DiagramView {
    text: String,
    state: State,
    places: Places,
    /// Its own among all diagrams of all docs.
    key: String,
    links: HashMap<String, DiagramLink>,
    /// The width it has to fit in.
    width: Option<f32>,
    answer: Option<Diagram>,
    asking: Task<()>,
    picture: Option<Picture>,
    /// What was zoomed in on.
    part: Option<Part>,
    drag: Option<Drag>,
    /// Where the diagram was drawn last.
    corner: Rc<Cell<Point<Pixels>>>,
    focus: FocusHandle,
}

struct Drag {
    last: Point<Pixels>,
    length: f32,
    is_held: bool,
}

/// A drag this long is not a click.
const DRAGGED: f32 = 4.;

impl EventEmitter<Asked> for DiagramView {}

impl DiagramView {
    pub fn new(text: String, state: State, places: Places, cx: &mut Context<Self>) -> Self {
        // The window keeps a drawn image until it is told not to.
        cx.on_release(|this, cx| {
            if let Some(picture) = this.picture.take() {
                cx.drop_image(picture.image, None);
            }
        })
        .detach();

        Self {
            text,
            state,
            places,
            key: String::new(),
            links: HashMap::new(),
            width: None,
            answer: None,
            asking: Task::ready(()),
            picture: None,
            part: None,
            drag: None,
            corner: Rc::default(),
            focus: cx.focus_handle(),
        }
    }

    /// Its size won't change by itself any more.
    pub const fn is_settled(&self) -> bool {
        self.answer.is_some()
    }

    pub fn shows(&self, text: &str) -> bool {
        self.text == text
    }

    /// Where it is now, and where its links lead now.
    pub fn place(&mut self, key: String, links: HashMap<String, DiagramLink>, cx: &mut Context<Self>) {
        self.key = key;

        if self.links != links {
            self.links = links;
            self.picture = None;
        }

        cx.notify();
    }

    fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.width == Some(width) {
            return;
        }

        self.width = Some(width);
        self.part = None;

        let asked = asked_for(&self.text, width, cx);
        let server = self.state.server.clone();

        self.asking = cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { server.diagram(&asked) }).await;
            let answer = answer.unwrap_or_else(|error| Diagram::Failed { problem: format!("{error:#}") });

            _ = this.update(cx, |this, cx| {
                this.answer = Some(answer);
                this.picture = None;
                cx.notify();
            });
        });

        cx.notify();
    }

    fn fit(&self) -> Option<Fit> {
        match &self.answer {
            Some(Diagram::Drawn { width, height, .. }) => Some(fit_in(self.width?, size(*width, *height))),
            _ => None,
        }
    }

    /// The picture for what is shown now, drawn anew only if something about it changed.
    fn picture(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<&Picture> {
        let shown = Shown { ink: ink(cx), part: self.part, fit: self.fit()? };

        if self.picture.as_ref().is_none_or(|picture| picture.shown != shown) {
            let before = self.picture.take();

            let Some(Diagram::Drawn { svg, .. }) = &self.answer else {
                return None;
            };

            match draw(svg, &self.links, shown, cx) {
                Ok(picture) => self.picture = Some(picture),
                Err(error) => eprintln!("A diagram can't be drawn: {error:#}"),
            }

            if let Some(before) = before {
                cx.drop_image(before.image, Some(window));
            }
        }

        self.picture.as_ref()
    }

    fn zoom(&mut self, by: f32, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let Some(fit) = self.fit().filter(Fit::is_scaled) else {
            return;
        };

        let scale = self.part.map_or(fit.scale(), |part| part.scale);
        let seen = if self.part.is_some() { fit.room } else { fit.shown };

        let at =
            at.map_or(point(seen.width / 2., seen.height / 2.), |at| (at - self.corner.get()).map(f32::from));

        self.part = fit.zoomed(self.part, scale * by, at);
        cx.notify();
    }

    fn show_whole(&mut self, cx: &mut Context<Self>) {
        self.part = None;
        cx.notify();
    }

    fn pan(&mut self, by: Point<f32>, cx: &mut Context<Self>) {
        if let Some((part, fit)) = self.part.zip(self.fit()) {
            self.part = Some(fit.moved(part, by));
            cx.notify();
        }
    }

    fn double_click(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        match (self.part, self.fit()) {
            (Some(_), _) => self.show_whole(cx),
            (None, Some(fit)) => self.zoom((1. / fit.scale()).max(2.), Some(at), cx),
            _ => {}
        }
    }

    fn drag_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.part.is_none() {
            return;
        }

        if let Some(drag) = self.drag.as_mut().filter(|drag| drag.is_held) {
            let by = (at - drag.last).map(f32::from);
            drag.last = at;
            drag.length += by.x.abs() + by.y.abs();
            self.pan(by, cx);
        }
    }

    /// What was dragged is still known when the click that ends it comes.
    fn let_go(&mut self) {
        if let Some(drag) = &mut self.drag {
            drag.is_held = false;
        }
    }

    fn press(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keys = event.keystroke.modifiers;

        if keys.control || keys.platform || keys.alt || !self.fit().is_some_and(|fit| fit.is_scaled()) {
            return;
        }

        match (event.keystroke.key.as_str(), self.part.is_some()) {
            ("+" | "=", _) => self.zoom(STEP, None, cx),
            ("-", _) => self.zoom(1. / STEP, None, cx),
            ("0" | "escape", true) => self.show_whole(cx),
            ("left", true) => self.pan(point(MOVE, 0.), cx),
            ("right", true) => self.pan(point(-MOVE, 0.), cx),
            ("up", true) => self.pan(point(0., MOVE), cx),
            ("down", true) => self.pan(point(0., -MOVE), cx),
            _ => return,
        }

        cx.stop_propagation();
    }

    fn open(&self, node: &Node, key: String, cx: &mut Context<Self>) {
        if self.drag.as_ref().is_some_and(|drag| drag.length > DRAGGED) {
            return;
        }

        if let Some(DiagramLink { path, anchor: Anchor::Found { lines } }) = self.links.get(&node.href) {
            let origin = Origin::Mark { area: Area::Page, key };
            cx.emit(Asked::Code { path: path.clone(), lines: Some(*lines), origin: Some(origin) });
        }
    }

    /// The places of the picture that lead to code.
    fn links(&self, picture: &Picture, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Part { scale, corner } =
            self.part.unwrap_or(Part { scale: picture.shown.fit.scale(), corner: point(0., 0.) });

        let links = picture.nodes.iter().enumerate().map(|(index, (node, bounds))| {
            let key = format!("{}#{index}", self.key);
            let (places, mark, node) = (self.places.clone(), key.clone(), node.clone());

            div()
                .id(("link", index))
                .role(Role::Link)
                .aria_label(node.label.clone())
                .absolute()
                .left(px((bounds.origin.x - corner.x) * scale))
                .top(px((bounds.origin.y - corner.y) * scale))
                .w(px(bounds.size.width * scale))
                .h(px(bounds.size.height * scale))
                .cursor_pointer()
                .on_prepaint(move |bounds, _, _| {
                    places.borrow_mut().mark_at(Area::Page, &mark, frame_of(bounds));
                })
                .test_support()
                .on_click(cx.listener(move |this, _, _, cx| this.open(&node, key.clone(), cx)))
                .into_any_element()
        });

        links.collect()
    }

    fn buttons(&self, fit: Fit, cx: &mut Context<Self>) -> Div {
        let scale = self.part.map_or(fit.scale(), |part| part.scale);

        let button = |name: &'static str, icon: &'static str, is_off: bool| {
            look::zoom_button(is_off)
                .id(name)
                .role(Role::Button)
                .aria_label(name)
                .test_support()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(look::zoom_icon(icon, cx))
        };

        let closer = button("Zoom in", "icons/plus.svg", scale >= fit.largest() * 0.999)
            .on_click(cx.listener(|this, _, _, cx| this.zoom(STEP * STEP, None, cx)));

        let further = button("Zoom out", "icons/minus.svg", self.part.is_none())
            .on_click(cx.listener(|this, _, _, cx| this.zoom(1. / (STEP * STEP), None, cx)));

        let whole = button("Reset zoom", "icons/rotate-ccw.svg", false)
            .on_click(cx.listener(|this, _, _, cx| this.show_whole(cx)));

        look::zoom_buttons(cx)
            .child(closer)
            .child(further)
            .when(self.part.is_some(), |this| this.child(whole))
    }

    fn drawn(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let fit = self.fit()?;
        self.picture(window, cx);
        let picture = self.picture.as_ref()?;
        let seen = if self.part.is_some() { fit.room } else { fit.shown }.map(px);
        let corner = self.corner.clone();

        let diagram = div()
            .id("diagram")
            .role(Role::GraphicsDocument)
            .aria_label("Diagram")
            .relative()
            .w(seen.width)
            .h(seen.height)
            .overflow_hidden()
            .on_prepaint(move |bounds, _, _| corner.set(bounds.origin))
            .test_support()
            .child(img(ImageSource::Render(picture.image.clone())).size_full())
            .children(self.links(picture, cx));

        if !fit.is_scaled() {
            return Some(diagram.into_any_element());
        }

        let diagram = diagram
            .when(self.part.is_some(), |this| this.cursor_grab())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.press(event, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _| {
                    this.drag = Some(Drag { last: event.position, length: 0., is_held: true });
                }),
            )
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    this.double_click(event.position(), cx);
                }
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                if event.modifiers.platform || event.modifiers.control {
                    let by = f32::from(event.delta.pixel_delta(window.line_height()).y).clamp(-24., 24.);
                    this.zoom((by * 0.02).exp2(), Some(event.position), cx);
                    cx.stop_propagation();
                }
            }))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                this.zoom(1. + event.delta, Some(event.position), cx);
            }));

        let view = cx.entity();

        // A drag goes on outside of the diagram.
        let dragging = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let dragged = view.clone();

                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.bubble() {
                        dragged.update(cx, |this, cx| this.drag_to(event.position, cx));
                    }
                });

                window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                    view.update(cx, |this, _| this.let_go());
                });
            },
        )
        .size_0()
        .absolute();

        Some(
            div()
                .relative()
                .w_full()
                .child(diagram)
                .child(dragging)
                .child(self.buttons(fit, cx))
                .into_any_element(),
        )
    }
}

impl Render for DiagramView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();

        let content = match &self.answer {
            Some(Diagram::Failed { problem }) => {
                let words: Vec<_> = problem.split_whitespace().collect();
                Some(problem_note(words.join(" ")).into_any_element())
            }
            _ => self.drawn(window, cx),
        };

        div()
            .w_full()
            .on_prepaint(move |bounds, _, cx| {
                _ = view.update(cx, |this, cx| this.set_width(bounds.size.width.into(), cx));
            })
            .children(content)
    }
}
