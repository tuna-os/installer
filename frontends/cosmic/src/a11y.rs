//! AccessKit nodes for widgets that publish none in the pinned libcosmic.
//!
//! `text_input` and `secure_input` do not implement `Widget::a11y_nodes`, so
//! a screen reader does not see them (#472). [`Field`] wraps one of them and
//! adds only that. It has no state and no layout node of its own: each call
//! goes to the content with the same tree and the same layout.

use cosmic::iced::advanced::widget::{operation, tree, Operation, Tree};
use cosmic::iced::advanced::{
    clipboard, layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget,
};
use cosmic::iced::{id::Id, Event, Length, Rectangle, Size, Vector};
use cosmic::{Element, Renderer, Theme};
use iced_accessibility::accesskit::{Action, Node, Rect, Role};
use iced_accessibility::{A11yTree, IdEq};

/// A text field with its accessibility node.
pub struct Field<'a, Message> {
    content: Element<'a, Message>,
    label: String,
    placeholder: String,
    /// The text of a plain field. `None` is a secret: a password field has
    /// no value to put in the node, whether its text is visible or not.
    value: Option<String>,
}

impl<'a, Message> Field<'a, Message> {
    /// A `text_input` that shows `value`.
    pub fn text(
        label: impl Into<String>,
        placeholder: impl Into<String>,
        value: impl Into<String>,
        content: impl Into<Element<'a, Message>>,
    ) -> Self {
        Self {
            content: content.into(),
            label: label.into(),
            placeholder: placeholder.into(),
            value: Some(value.into()),
        }
    }

    /// A `secure_input`. It does not take the secret, so it cannot leak it.
    pub fn password(
        label: impl Into<String>,
        placeholder: impl Into<String>,
        content: impl Into<Element<'a, Message>>,
    ) -> Self {
        Self {
            content: content.into(),
            label: label.into(),
            placeholder: placeholder.into(),
            value: None,
        }
    }

    fn node(&self, bounds: Rectangle) -> Node {
        let mut node = Node::new(match self.value {
            Some(_) => Role::TextInput,
            None => Role::PasswordInput,
        });
        node.set_label(self.label.clone());
        node.set_placeholder(self.placeholder.clone());
        if let Some(value) = &self.value {
            node.set_value(value.clone());
        }
        node.set_bounds(Rect::new(
            f64::from(bounds.x),
            f64::from(bounds.y),
            f64::from(bounds.x + bounds.width),
            f64::from(bounds.y + bounds.height),
        ));
        node.add_action(Action::Focus);
        node
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Field<'_, Message> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.content.as_widget_mut().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let (Event::A11y(target, request), Some(id)) = (event, self.id()) {
            if request.action == Action::Focus && IdEq::eq(target, &id) {
                self.operate(tree, layout, renderer, &mut operation::focusable::focus(id));
                shell.request_redraw();
                shell.capture_event();
                return;
            }
        }
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }

    /// The id is the content's own: the shell looks up the keyboard focus by
    /// it, and reports the focus only for a node with the same id.
    fn a11y_nodes(&self, layout: Layout<'_>, _tree: &Tree, _cursor: mouse::Cursor) -> A11yTree {
        self.id().map_or_else(A11yTree::default, |id| {
            A11yTree::leaf(self.node(layout.bounds()), id)
        })
    }

    fn id(&self) -> Option<Id> {
        self.content.as_widget().id()
    }

    fn set_id(&mut self, id: Id) {
        self.content.as_widget_mut().set_id(id);
    }

    fn drag_destinations(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        dnd_rectangles: &mut clipboard::DndDestinationRectangles,
    ) {
        self.content
            .as_widget()
            .drag_destinations(tree, layout, renderer, dnd_rectangles);
    }
}

impl<'a, Message: 'a> From<Field<'a, Message>> for Element<'a, Message> {
    fn from(field: Field<'a, Message>) -> Self {
        Element::new(field)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
    use cosmic::iced::{Font, Pixels};
    use cosmic::widget;
    use iced_accessibility::accesskit::{ActionRequest, NodeId, TreeId};
    use iced_accessibility::A11yNode;

    const SECRET: &str = "hunter2-correct-horse";

    fn plain(id: Id) -> Element<'static, String> {
        let input = widget::text_input("For example alex", "alex")
            .id(id)
            .on_input(|text| text);
        Field::text("Username", "For example alex", "alex", input).into()
    }

    fn secret(id: Id, hidden: bool) -> Element<'static, String> {
        let input = widget::secure_input("Required", SECRET, Some(String::new()), hidden)
            .id(id)
            .on_input(|text| text);
        Field::password("Password", "Required", input).into()
    }

    /// The software renderer: no GPU and no window.
    fn renderer() -> Renderer {
        use cosmic::iced::advanced::renderer::Headless;
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(Renderer::new(
                Font::DEFAULT,
                Pixels(14.0),
                Some("tiny-skia"),
            ))
            .unwrap()
    }

    fn node_of(field: &Element<'_, String>) -> A11yNode {
        let layout = layout::Node::new(Size::new(260.0, 32.0));
        let tree = field.as_widget().a11y_nodes(
            Layout::new(&layout),
            &Tree::empty(),
            mouse::Cursor::Unavailable,
        );
        assert!(tree.children().is_empty());
        assert_eq!(tree.root().len(), 1);
        tree.root()[0].clone()
    }

    #[test]
    fn a_text_field_is_a_named_text_input_with_its_value() {
        let node = node_of(&plain(Id::unique()));
        let node = node.node();
        assert_eq!(node.role(), Role::TextInput);
        assert_eq!(node.label(), Some("Username"));
        assert_eq!(node.placeholder(), Some("For example alex"));
        assert_eq!(node.value(), Some("alex"));
        assert_eq!(node.bounds(), Some(Rect::new(0.0, 0.0, 260.0, 32.0)));
        assert!(node.supports_action(Action::Focus));
    }

    #[test]
    fn a_password_field_never_has_the_secret() {
        for hidden in [true, false] {
            let node = node_of(&secret(Id::unique(), hidden));
            assert_eq!(node.node().role(), Role::PasswordInput);
            assert_eq!(node.node().label(), Some("Password"));
            assert_eq!(node.node().value(), None);
            let debug = format!("{node:?}");
            assert!(!debug.contains(SECRET), "{debug}");
        }
    }

    #[test]
    fn the_node_has_the_id_of_the_wrapped_widget() {
        for id in [Id::unique(), Id::new("username")] {
            assert_eq!(node_of(&plain(id.clone())).id(), &id.into());
        }
        // The runtime gives the id of the last frame to the new widget.
        let mut field = plain(Id::unique());
        let kept = Id::unique();
        field.as_widget_mut().set_id(kept.clone());
        assert_eq!(node_of(&field).id(), &kept.into());
    }

    /// A focus request from the screen reader reaches the one field it
    /// names, and the lookup of the shell finds the id of that field's node.
    #[test]
    fn a_focus_request_focuses_only_its_field() {
        let (first, second) = (Id::unique(), Id::unique());
        let mut renderer = renderer();
        let mut ui = UserInterface::build(
            widget::column::with_children(vec![plain(first.clone()), secret(second.clone(), true)]),
            Size::new(400.0, 200.0),
            Cache::new(),
            &mut renderer,
        );
        let mut focus = |target: &Id| {
            let target_node = NodeId::from(iced_accessibility::A11yId::from(target.clone()));
            let request = ActionRequest {
                action: Action::Focus,
                target_tree: TreeId::ROOT,
                target_node,
                data: None,
            };
            let mut messages = Vec::new();
            // The id as the shell makes it from the node of the request.
            let _ = ui.update(
                &[Event::A11y(Id::from(target_node.0), request)],
                mouse::Cursor::Unavailable,
                &mut renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            assert!(messages.is_empty(), "{messages:?}");
            let is_focused = |ui: &mut UserInterface<'_, _, _, _>, id: &Id| {
                let mut find = operation::focusable::is_focused(id.clone());
                ui.operate(&renderer, &mut operation::black_box(&mut find));
                matches!(find.finish(), operation::Outcome::Some(true))
            };
            [is_focused(&mut ui, &first), is_focused(&mut ui, &second)]
        };
        assert_eq!(focus(&Id::unique()), [false, false]);
        assert_eq!(focus(&second), [false, true]);
    }
}
