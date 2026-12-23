//! AccessKit nodes for widgets that publish none, or no usable one, in the
//! pinned libcosmic.
//!
//! `text_input`, `secure_input`, `dropdown`, `radio`, `toggler` and the linear
//! progress bar do not implement `Widget::a11y_nodes`, so a screen reader does
//! not see them (#472). [`Field`] wraps one of the first two, [`Control`] one
//! of the others. The buttons of a list have no name and no selected state:
//! [`PickList`] wraps the list and adds them. These wrappers have no state and
//! no layout node of their own: each call goes to the content with the same
//! tree and the same layout.
//!
//! `checkbox` has a node, but takes no focus and no key, so it does nothing
//! for the keyboard or for a request of the screen reader (#675). [`Check`]
//! wraps it and adds the focus, the keys and a node that tells the truth.

use cosmic::iced::advanced::widget::{operation, tree, Operation, Tree};
use cosmic::iced::advanced::{
    clipboard, layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget,
};
use cosmic::iced::{
    id::Id, keyboard, touch, Border, Color, Event, Length, Rectangle, Size, Vector,
};
use cosmic::{widget, Element, Renderer, Theme};
use iced_accessibility::accesskit::{Action, Node, Rect, Role, Toggled};
use iced_accessibility::{A11yTree, IdEq};

/// The methods of `Widget` that a wrapper gives to its `content` unchanged:
/// all but `update` and `a11y_nodes`.
macro_rules! delegate_to_content {
    () => {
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
    };
}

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
        node.set_bounds(node_bounds(bounds));
        node.add_action(Action::Focus);
        node
    }
}

fn node_bounds(bounds: Rectangle) -> Rect {
    Rect::new(
        f64::from(bounds.x),
        f64::from(bounds.y),
        f64::from(bounds.x + bounds.width),
        f64::from(bounds.y + bounds.height),
    )
}

/// The widget that a screen reader wants to focus, when `event` is such a
/// request.
///
/// A [`Field`] or a [`Check`] moves the focus from and to itself. The application must also
/// run the focus operation over the window: no other widget handles the
/// request, and a button keeps an old focus.
pub fn focus_target(event: &Event) -> Option<&Id> {
    match event {
        Event::A11y(target, request) if request.action == Action::Focus => Some(target),
        _ => None,
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Field<'_, Message> {
    delegate_to_content!();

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
        if let (Some(target), Some(id)) = (focus_target(event), self.id()) {
            if IdEq::eq(target, &id) {
                self.operate(tree, layout, renderer, &mut operation::focusable::focus(id));
                shell.request_redraw();
                shell.capture_event();
                return;
            }
            // The focus goes to another widget. `text_input` clears an old
            // focus only in a rebuild; until then it would take the keys.
            self.operate(tree, layout, renderer, &mut operation::focusable::unfocus());
        }
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    /// The id is the content's own: the shell looks up the keyboard focus by
    /// it, and reports the focus only for a node with the same id.
    fn a11y_nodes(&self, layout: Layout<'_>, _tree: &Tree, _cursor: mouse::Cursor) -> A11yTree {
        self.id().map_or_else(A11yTree::default, |id| {
            A11yTree::leaf(self.node(layout.bounds()), id)
        })
    }
}

impl<'a, Message: 'a> From<Field<'a, Message>> for Element<'a, Message> {
    fn from(field: Field<'a, Message>) -> Self {
        Element::new(field)
    }
}

/// The ids of the [`Control`] nodes.
///
/// `Id::new` takes a new number at each call, also for the same name, and the
/// number is the id of the node. An id made in view code would be a new node in
/// each frame, so each one is made here, once.
pub mod node_id {
    use cosmic::iced::id::Id;
    use std::sync::LazyLock;

    pub static FILESYSTEM: LazyLock<Id> = LazyLock::new(|| Id::new("filesystem"));
    pub static DISK_ENCRYPTION: LazyLock<Id> = LazyLock::new(|| Id::new("disk-encryption"));
    pub static LOCATION_SERVICES: LazyLock<Id> = LazyLock::new(|| Id::new("location-services"));
    pub static SOURCE_DOWNLOAD: LazyLock<Id> = LazyLock::new(|| Id::new("source-download"));
    pub static SOURCE_LOCAL: LazyLock<Id> = LazyLock::new(|| Id::new("source-local"));
    pub static NETWORK_CHECK: LazyLock<Id> = LazyLock::new(|| Id::new("network-check"));
    pub static DISK_SCAN: LazyLock<Id> = LazyLock::new(|| Id::new("disk-scan"));
    pub static INSTALL_PROGRESS: LazyLock<Id> = LazyLock::new(|| Id::new("install-progress"));
}

/// What a [`Control`] is, and its state.
enum Kind {
    /// The text of the selected option.
    Dropdown(Option<String>),
    /// The detail line, and selected or not.
    Radio(String, bool),
    /// The detail line, and on or off.
    Toggler(String, bool),
    /// 0 to 100, or `None` for an indeterminate bar.
    Progress(Option<f64>),
}

/// A dropdown, radio, toggler or progress bar with its accessibility node.
///
/// The node offers no action: the pinned widgets take no focus and do nothing
/// with a request of a screen reader.
pub struct Control<'a, Message> {
    content: Element<'a, Message>,
    label: String,
    node_id: Id,
    kind: Kind,
}

impl<'a, Message> Control<'a, Message> {
    fn new(
        label: impl Into<String>,
        node_id: &Id,
        kind: Kind,
        content: impl Into<Element<'a, Message>>,
    ) -> Self {
        Self {
            content: content.into(),
            label: label.into(),
            node_id: node_id.clone(),
            kind,
        }
    }

    /// A `dropdown` that shows the option `selected`.
    pub fn dropdown(
        label: impl Into<String>,
        node_id: &Id,
        selected: Option<String>,
        content: impl Into<Element<'a, Message>>,
    ) -> Self {
        Self::new(label, node_id, Kind::Dropdown(selected), content)
    }

    /// A `radio`, with the title and the detail line of its choice.
    pub fn radio(
        label: impl Into<String>,
        node_id: &Id,
        detail: impl Into<String>,
        selected: bool,
        content: impl Into<Element<'a, Message>>,
    ) -> Self {
        Self::new(
            label,
            node_id,
            Kind::Radio(detail.into(), selected),
            content,
        )
    }

    /// A `toggler`, with the title and the detail line of its row.
    pub fn toggler(
        label: impl Into<String>,
        node_id: &Id,
        detail: impl Into<String>,
        on: bool,
        content: impl Into<Element<'a, Message>>,
    ) -> Self {
        Self::new(label, node_id, Kind::Toggler(detail.into(), on), content)
    }

    /// A linear progress bar. `fraction` is 0 to 1, or `None` for an
    /// indeterminate bar.
    pub fn progress(
        label: impl Into<String>,
        node_id: &Id,
        fraction: Option<f32>,
        content: impl Into<Element<'a, Message>>,
    ) -> Self {
        // Whole percents, as the page shows them.
        let percent = fraction.map(|f| f64::from((f * 100.0).round().clamp(0.0, 100.0)));
        Self::new(label, node_id, Kind::Progress(percent), content)
    }

    fn node(&self, bounds: Rectangle) -> Node {
        let mut node = Node::new(match self.kind {
            Kind::Dropdown(_) => Role::ComboBox,
            Kind::Radio(..) => Role::RadioButton,
            Kind::Toggler(..) => Role::Switch,
            Kind::Progress(_) => Role::ProgressIndicator,
        });
        node.set_label(self.label.clone());
        node.set_bounds(node_bounds(bounds));
        match &self.kind {
            Kind::Dropdown(Some(option)) => {
                node.set_value(option.clone());
                // The locked accesskit_atspi_common passes only a numeric
                // value on to AT-SPI, but always the description.
                node.set_description(option.clone());
            }
            Kind::Radio(detail, on) | Kind::Toggler(detail, on) => {
                node.set_description(detail.clone());
                node.set_toggled(Toggled::from(*on));
            }
            Kind::Progress(Some(percent)) => {
                node.set_numeric_value(*percent);
                node.set_min_numeric_value(0.0);
                node.set_max_numeric_value(100.0);
            }
            Kind::Dropdown(None) | Kind::Progress(None) => {}
        }
        node
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Control<'_, Message> {
    delegate_to_content!();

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
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    /// The node has its own id: the content has none, a new one in each frame,
    /// or a set of two, which cannot be the id of a node.
    fn a11y_nodes(&self, layout: Layout<'_>, _tree: &Tree, _cursor: mouse::Cursor) -> A11yTree {
        A11yTree::leaf(self.node(layout.bounds()), self.node_id.clone())
    }
}

impl<'a, Message: 'a> From<Control<'a, Message>> for Element<'a, Message> {
    fn from(control: Control<'a, Message>) -> Self {
        Element::new(control)
    }
}

/// What a screen reader gets for one row of a [`PickList`].
pub struct Row {
    pub label: String,
    /// The second line of the row, when it has one.
    pub detail: Option<String>,
    pub selected: bool,
}

/// A list of `list::button` rows, of which one can be chosen, with the name and
/// the state of each row.
///
/// `ListColumn` makes the button of a row itself and has no way to name it, so
/// this wraps the whole list. The node of a row stays the node of its button,
/// with the same id: the shell looks up the keyboard focus by it.
pub struct PickList<'a, Message> {
    content: Element<'a, Message>,
    rows: Vec<Row>,
}

impl<'a, Message> PickList<'a, Message> {
    /// `rows` are the rows of `content`, in the same order.
    pub fn new(rows: Vec<Row>, content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            rows,
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for PickList<'_, Message> {
    delegate_to_content!();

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
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    /// One leaf for each row. The text and the check mark in the button say
    /// what the leaf says, and the mark has no name, so they are left out.
    fn a11y_nodes(&self, layout: Layout<'_>, tree: &Tree, cursor: mouse::Cursor) -> A11yTree {
        let list = self.content.as_widget().a11y_nodes(layout, tree, cursor);
        let mut buttons = list.root().clone();
        buttons.retain(|n| n.node().role() == Role::Button);
        // A row with the name of another row is worse than one with no name:
        // the row can be the disk to erase.
        if buttons.len() != self.rows.len() {
            return list;
        }
        for (button, row) in buttons.iter_mut().zip(&self.rows) {
            let node = button.node_mut();
            node.set_role(Role::RadioButton);
            node.clear_children();
            node.set_label(row.label.clone());
            if let Some(detail) = &row.detail {
                node.set_description(detail.clone());
            }
            node.set_selected(row.selected);
            // The checked state of a radio button comes only from `toggled`.
            node.set_toggled(Toggled::from(row.selected));
        }
        A11yTree::new(buttons, Vec::new())
    }
}

impl<'a, Message: 'a> From<PickList<'a, Message>> for Element<'a, Message> {
    fn from(list: PickList<'a, Message>) -> Self {
        Element::new(list)
    }
}

/// A checkbox that the keyboard and a screen reader can operate.
///
/// The checkbox of libcosmic draws the box and handles the pointer.
pub struct Check<'a, Message> {
    content: Element<'a, Message>,
    id: Id,
    label: String,
    checked: bool,
    /// What a toggle publishes. `None` is a disabled checkbox.
    on_toggle: Option<Message>,
}

impl<'a, Message: Clone + 'a> Check<'a, Message> {
    /// `on_toggle` gets the new state.
    ///
    /// Keep `id` in a static. The number of an id is the id of the node, and
    /// `Id::new` makes a new number each time, also for the same name.
    pub fn new(
        label: impl Into<String>,
        id: Id,
        checked: bool,
        on_toggle: Option<impl FnOnce(bool) -> Message>,
    ) -> Self {
        let label = label.into();
        let on_toggle = on_toggle.map(|toggle| toggle(!checked));
        let content = widget::checkbox(checked)
            .label(label.clone())
            .on_toggle_maybe(on_toggle.clone().map(|message| move |_| message.clone()))
            .into();
        Self {
            content,
            id,
            label,
            checked,
            on_toggle,
        }
    }
}

/// The keyboard focus of a [`Check`].
#[derive(Default)]
struct CheckState {
    is_focused: bool,
}

impl operation::Focusable for CheckState {
    fn is_focused(&self) -> bool {
        self.is_focused
    }

    fn focus(&mut self) {
        self.is_focused = true;
    }

    fn unfocus(&mut self) {
        self.is_focused = false;
    }
}

/// The width of the focus ring of a [`Check`], and its gap to the content.
const FOCUS_RING: f32 = 2.0;

/// Whether `key` toggles a checkbox. The space bar is a character for winit.
fn is_toggle_key(key: &keyboard::Key) -> bool {
    match key {
        keyboard::Key::Named(named) => *named == keyboard::key::Named::Enter,
        keyboard::Key::Character(text) => text.as_str() == " ",
        keyboard::Key::Unidentified => false,
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Check<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<CheckState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(CheckState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&mut self, tree: &mut Tree) {
        if self.on_toggle.is_none() {
            tree.state.downcast_mut::<CheckState>().is_focused = false;
        }
        tree.diff_children(std::slice::from_mut(&mut self.content));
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
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        // Around the content, like the ring of a button: it takes no space.
        if tree.state.downcast_ref::<CheckState>().is_focused {
            let cosmic = theme.cosmic();
            renderer::Renderer::fill_quad(
                renderer,
                renderer::Quad {
                    bounds: layout.bounds().expand(2.0 * FOCUS_RING),
                    border: Border {
                        width: FOCUS_RING,
                        color: cosmic.accent_color().into(),
                        radius: cosmic.corner_radii.radius_xs.into(),
                    },
                    ..renderer::Quad::default()
                },
                Color::TRANSPARENT,
            );
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if self.on_toggle.is_some() {
            let state = tree.state.downcast_mut::<CheckState>();
            operation.focusable(Some(&self.id), layout.bounds(), state);
        }
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        let state = tree.state.downcast_mut::<CheckState>();
        let was_focused = state.is_focused;
        match event {
            Event::A11y(..) => {
                if let Some(target) = focus_target(event) {
                    state.is_focused = self.on_toggle.is_some() && IdEq::eq(target, &self.id);
                    if state.is_focused {
                        shell.request_redraw();
                        shell.capture_event();
                        return;
                    }
                }
            }
            // Also when another widget took the press.
            Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if !cursor.is_over(layout.bounds()) =>
            {
                state.is_focused = false;
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key, repeat: false, ..
            }) if state.is_focused && !shell.is_event_captured() && is_toggle_key(key) => {
                if let Some(message) = &self.on_toggle {
                    shell.publish(message.clone());
                    shell.capture_event();
                    return;
                }
            }
            _ => {}
        }
        if state.is_focused != was_focused {
            shell.request_redraw();
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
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
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    /// One node. The nodes of the content would show the control twice.
    fn a11y_nodes(&self, layout: Layout<'_>, _tree: &Tree, _cursor: mouse::Cursor) -> A11yTree {
        let mut node = Node::new(Role::CheckBox);
        node.set_label(self.label.clone());
        node.set_toggled(Toggled::from(self.checked));
        node.set_bounds(node_bounds(layout.bounds()));
        if self.on_toggle.is_some() {
            node.add_action(Action::Focus);
            node.add_action(Action::Click);
        } else {
            node.set_disabled();
        }
        A11yTree::leaf(node, self.id.clone())
    }

    fn id(&self) -> Option<Id> {
        Some(self.id.clone())
    }

    fn set_id(&mut self, id: Id) {
        self.id = id;
    }
}

impl<'a, Message: Clone + 'a> From<Check<'a, Message>> for Element<'a, Message> {
    fn from(check: Check<'a, Message>) -> Self {
        Element::new(check)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::iced::platform_specific::shell::update_interface;
    use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
    use cosmic::iced::{Font, Pixels, Point};
    use iced_accessibility::accesskit::{ActionRequest, NodeId, TreeId};
    use iced_accessibility::A11yNode;

    const SECRET: &str = "hunter2-correct-horse";

    fn plain(id: Id) -> Element<'static, String> {
        let input = widget::text_input("For example alex", "alex")
            .id(id)
            .on_input(|text| format!("username={text}"));
        Field::text("Username", "For example alex", "alex", input).into()
    }

    fn secret(id: Id, hidden: bool) -> Element<'static, String> {
        let input = widget::secure_input("Required", SECRET, Some(String::new()), hidden)
            .id(id)
            .on_input(|text| format!("password={text}"));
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

    static TEST_ID: std::sync::LazyLock<Id> = std::sync::LazyLock::new(|| Id::new("test"));

    /// The node of `control`: with its label, its bounds and its fixed id, and
    /// with no action, because the pinned widgets do nothing with one.
    fn control_node(control: Control<'static, String>) -> Node {
        let node = node_of(&control.into());
        assert_eq!(
            NodeId::from(node.id().clone()).0,
            u64::from(TEST_ID.clone())
        );
        let node = node.node();
        assert_eq!(node.label(), Some("Name"));
        assert_eq!(node.bounds(), Some(Rect::new(0.0, 0.0, 260.0, 32.0)));
        for action in [Action::Focus, Action::Click] {
            assert!(!node.supports_action(action), "{action:?}");
        }
        node.clone()
    }

    #[test]
    fn a_dropdown_is_a_named_combo_box_with_its_option() {
        for selected in [Some(1), None] {
            let options = vec!["ext4".to_string(), "btrfs".to_string()];
            let option = selected.map(|i: usize| options[i].clone());
            let content = widget::dropdown(options, selected, |i| i.to_string());
            let node = control_node(Control::dropdown("Name", &TEST_ID, option.clone(), content));
            assert_eq!(node.role(), Role::ComboBox);
            assert_eq!(node.value(), option.as_deref());
            assert_eq!(node.description(), option.as_deref());
        }
    }

    #[test]
    fn a_radio_and_a_toggler_have_their_detail_and_state() {
        for on in [true, false] {
            let content = widget::radio(widget::text::body(""), true, Some(on), |_| String::new());
            let radio = control_node(Control::radio("Name", &TEST_ID, "Detail", on, content));
            assert_eq!(radio.role(), Role::RadioButton);
            let content = widget::toggler(on).on_toggle(|on| on.to_string());
            let toggler = control_node(Control::toggler("Name", &TEST_ID, "Detail", on, content));
            assert_eq!(toggler.role(), Role::Switch);
            for node in [radio, toggler] {
                assert_eq!(node.description(), Some("Detail"));
                assert_eq!(node.toggled(), Some(Toggled::from(on)));
            }
        }
    }

    /// A list of two rows, the second one selected, with `names` for a screen
    /// reader.
    fn pick_list(names: &[&str]) -> Element<'static, String> {
        let mut list = widget::list_column();
        for (row, selected) in [("Disk one", false), ("Disk two", true)] {
            let button = widget::list::button(widget::text::body(row));
            list = list.add(button.on_press(row.to_string()).selected(selected));
        }
        let rows = names
            .iter()
            .map(|name| Row {
                label: name.to_string(),
                detail: Some(format!("{name} detail")),
                selected: *name == "Disk two",
            })
            .collect();
        PickList::new(rows, list).into()
    }

    /// The node of a row is that of its button: a focus on the id of the node
    /// goes to the row, and Enter picks it.
    #[test]
    fn a_pick_row_has_its_name_and_state_and_the_id_of_its_button() {
        let mut page = Page::new(vec![pick_list(&["Disk one", "Disk two"])]);
        let tree = page.ui.a11y_nodes(mouse::Cursor::Unavailable);
        assert!(tree.children().is_empty(), "{:?}", tree.children());
        assert_eq!(tree.root().len(), 2);
        for (node, name) in tree.root().iter().zip(["Disk one", "Disk two"]) {
            let selected = name == "Disk two";
            let id = Id::from(NodeId::from(node.id().clone()).0);
            let node = node.node();
            assert_eq!(node.role(), Role::RadioButton);
            assert_eq!(node.label(), Some(name));
            assert_eq!(node.description(), Some(&*format!("{name} detail")));
            assert_eq!(node.is_selected(), Some(selected));
            assert_eq!(node.toggled(), Some(Toggled::from(selected)));
            assert!(node.children().is_empty());
            assert!(node.bounds().is_some_and(|b| b.area() > 0.0));

            page.ui.operate(
                &page.renderer,
                &mut operation::focusable::focus::<()>(id.clone()),
            );
            assert!(page.is_focused(&id));
            let enter = keyboard::Key::Named(keyboard::key::Named::Enter);
            assert_eq!(page.send(press(enter, false)), [name]);
        }
    }

    /// A Click request to a row picks that row and presses no other button: the
    /// row can be the disk to erase.
    #[test]
    fn a_click_request_to_a_pick_row_picks_only_that_row() {
        let before = Id::unique();
        let mut page = Page::new(vec![
            button(&before, Some("before")),
            pick_list(&["Disk one", "Disk two"]),
        ]);
        let tree = page.ui.a11y_nodes(mouse::Cursor::Unavailable);
        let rows = ["Disk one", "Disk two"].map(|name| {
            let mut nodes = tree.root().iter().chain(tree.children());
            let node = nodes
                .find(|n| n.node().label() == Some(name))
                .unwrap_or_else(|| panic!("no {name}"));
            (name, Id::from(NodeId::from(node.id().clone()).0))
        });

        for (name, id) in rows.iter().rev() {
            assert_eq!(page.send(request(Action::Click, id)), [*name]);
            assert!(page.is_focused(id));
            assert!(!page.is_focused(&before));
        }
    }

    /// The wrong name on a row could be the wrong disk to erase.
    #[test]
    fn a_pick_list_never_names_rows_that_do_not_match() {
        let page = Page::new(vec![pick_list(&["Disk two"])]);
        let tree = page.ui.a11y_nodes(mouse::Cursor::Unavailable);
        assert_eq!(tree.root().len(), 2);
        for node in tree.root() {
            assert_eq!(node.node().role(), Role::Button);
            assert_eq!(node.node().label(), None);
        }
    }

    #[test]
    fn only_a_determinate_progress_bar_has_a_number() {
        for (fraction, percent) in [(0.0, 0.0), (0.42, 42.0), (1.0, 100.0), (1.5, 100.0)] {
            let content = widget::progress_bar::determinate_linear(fraction);
            let node = control_node(Control::progress("Name", &TEST_ID, Some(fraction), content));
            assert_eq!(node.role(), Role::ProgressIndicator);
            assert_eq!(node.numeric_value(), Some(percent));
            assert_eq!(node.min_numeric_value(), Some(0.0));
            assert_eq!(node.max_numeric_value(), Some(100.0));
        }
        let content = widget::progress_bar::indeterminate_linear();
        let node = control_node(Control::progress("Name", &TEST_ID, None, content));
        assert_eq!(node.role(), Role::ProgressIndicator);
        assert_eq!(node.numeric_value(), None);
        assert_eq!(node.min_numeric_value(), None);
        assert_eq!(node.max_numeric_value(), None);
    }

    /// The wrapper is transparent: a click still reaches the widget.
    #[test]
    fn a_wrapped_toggler_still_takes_a_click() {
        let toggler = widget::toggler(false).on_toggle(|on| format!("on={on}"));
        let control = Control::toggler("Name", &TEST_ID, "Detail", false, toggler);
        let mut page = Page::new(vec![control.into()]);
        let mut messages = Vec::new();
        for event in [
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ] {
            let _ = page.ui.update(
                &[Event::Mouse(event)],
                mouse::Cursor::Available(cosmic::iced::Point::new(5.0, 5.0)),
                &mut page.renderer,
                &mut clipboard::Null,
                &mut messages,
            );
        }
        assert_eq!(messages, ["on=true"]);
    }

    /// The event of the shell for a focus request to the node of `target`.
    fn focus_request(target: &Id) -> Event {
        request(Action::Focus, target)
    }

    /// The event of the shell for a request to the node of `target`.
    fn request(action: Action, target: &Id) -> Event {
        let target_node = NodeId::from(iced_accessibility::A11yId::from(target.clone()));
        let request = ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        };
        // The id as the shell makes it from the node of the request.
        Event::A11y(Id::from(target_node.0), request)
    }

    /// The user types `x`.
    fn type_x() -> Event {
        press(keyboard::Key::Character("x".into()), false)
    }

    fn press(key: keyboard::Key, repeat: bool) -> Event {
        let text = match &key {
            keyboard::Key::Character(text) => Some(text.clone()),
            _ => None,
        };
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text,
            repeat,
        })
    }

    /// A page as the shell holds it: no rebuild between two events.
    struct Page {
        ui: UserInterface<'static, String, Theme, Renderer>,
        renderer: Renderer,
        cursor: mouse::Cursor,
    }

    impl Page {
        fn new(children: Vec<Element<'static, String>>) -> Self {
            let mut renderer = renderer();
            let ui = UserInterface::build(
                widget::column::with_children(children),
                Size::new(400.0, 200.0),
                Cache::new(),
                &mut renderer,
            );
            Self {
                ui,
                renderer,
                cursor: mouse::Cursor::Unavailable,
            }
        }

        /// The next frame, with new widgets and the state of the old ones.
        fn rebuild(self, children: Vec<Element<'static, String>>) -> Self {
            let mut renderer = self.renderer;
            let ui = UserInterface::build(
                widget::column::with_children(children),
                Size::new(400.0, 200.0),
                self.ui.into_cache(),
                &mut renderer,
            );
            Self {
                ui,
                renderer,
                cursor: self.cursor,
            }
        }

        /// The nodes of the page with the id `id`.
        fn nodes(&self, id: &Id) -> Vec<Node> {
            let tree = self.ui.a11y_nodes(self.cursor);
            let id = NodeId::from(iced_accessibility::A11yId::from(id.clone()));
            tree.root()
                .iter()
                .chain(tree.children())
                .filter(|node| NodeId::from(node.id().clone()) == id)
                .map(|node| node.node().clone())
                .collect()
        }

        /// Clicks with the pointer in the middle of the node with the id `id`.
        fn click_at(&mut self, id: &Id) -> Vec<String> {
            let bounds = self.nodes(id)[0].bounds().unwrap();
            self.cursor = mouse::Cursor::Available(Point::new(
                ((bounds.x0 + bounds.x1) / 2.0) as f32,
                ((bounds.y0 + bounds.y1) / 2.0) as f32,
            ));
            let messages = self.send_all(&[
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ]);
            self.cursor = mouse::Cursor::Unavailable;
            messages
        }

        /// The pixels of the page.
        fn pixels(&mut self) -> Vec<u8> {
            use cosmic::iced::advanced::renderer::Headless;
            let style = renderer::Style {
                icon_color: Color::BLACK,
                text_color: Color::BLACK,
                scale_factor: 1.0,
            };
            self.ui.draw(
                &mut self.renderer,
                &Theme::light(),
                &style,
                mouse::Cursor::Unavailable,
            );
            self.renderer
                .screenshot(Size::new(400, 200), 1.0, Color::WHITE)
        }

        /// Sends one event and returns the messages of the widgets.
        fn send(&mut self, event: Event) -> Vec<String> {
            self.send_all(&[event])
        }

        /// Sends the events in one batch, through the update of the shell.
        fn send_all(&mut self, events: &[Event]) -> Vec<String> {
            let mut messages = Vec::new();
            let (_, statuses) = update_interface(
                &mut self.ui,
                events,
                self.cursor,
                &mut self.renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            // The shell pairs each event with its status.
            assert_eq!(statuses.len(), events.len());
            messages
        }

        fn is_focused(&mut self, id: &Id) -> bool {
            let mut find = operation::focusable::is_focused(id.clone());
            self.ui
                .operate(&self.renderer, &mut operation::black_box(&mut find));
            matches!(find.finish(), operation::Outcome::Some(true))
        }
    }

    /// The focus moves with each request, in both directions, and the old
    /// field does not get the next key. There is no rebuild in between, so
    /// `text_input` does not clear an old focus itself.
    #[test]
    fn a_focus_request_moves_the_focus_to_its_field() {
        let (first, second) = (Id::unique(), Id::unique());
        let mut page = Page::new(vec![plain(first.clone()), secret(second.clone(), true)]);

        for (target, focused, typed) in [
            (&Id::unique(), [false, false], None),
            (&second, [false, true], Some(format!("password={SECRET}x"))),
            (&first, [true, false], Some("username=alexx".to_string())),
            (&second, [false, true], Some(format!("password={SECRET}xx"))),
            (
                &second,
                [false, true],
                Some(format!("password={SECRET}xxx")),
            ),
        ] {
            let messages = page.send(focus_request(target));
            assert!(messages.is_empty(), "{messages:?}");
            assert_eq!([page.is_focused(&first), page.is_focused(&second)], focused);
            assert_eq!(page.send(type_x()), Vec::from_iter(typed));
        }
    }

    fn button(id: &Id, message: Option<&str>) -> Element<'static, String> {
        widget::button::standard("Button")
            .id(id.clone())
            .on_press_maybe(message.map(str::to_string))
            .into()
    }

    /// The button of libcosmic publishes on a Click for any node, and the
    /// first one in the window wins. The shell must route the request.
    #[test]
    fn a_click_request_presses_only_its_target() {
        let ids = [(); 3].map(|()| Id::unique());
        let [first, second, third] = &ids;
        let mut page = Page::new(vec![
            button(first, Some("first")),
            button(second, Some("second")),
            button(third, Some("third")),
        ]);

        for (target, message) in [
            (second, "second"),
            (third, "third"),
            (first, "first"),
            (first, "first"),
        ] {
            assert_eq!(page.send(request(Action::Click, target)), [message]);
            for id in &ids {
                assert_eq!(page.is_focused(id), id == target);
            }
        }
    }

    /// Nothing is pressed, and the focus stays where it was.
    #[test]
    fn a_click_request_without_an_enabled_target_does_nothing() {
        let [first, disabled, field, check, last] = [(); 5].map(|()| Id::unique());
        let submit = widget::text_input("", "alex")
            .id(field.clone())
            .on_submit(|_| "submit".to_string());
        // It advertises Click, but takes no focus and no key.
        let mut checkbox: Element<'static, String> = widget::checkbox(false)
            .on_toggle(|_| "check".to_string())
            .into();
        checkbox.as_widget_mut().set_id(check.clone());
        let mut page = Page::new(vec![
            button(&first, Some("first")),
            button(&disabled, None),
            Field::text("Username", "", "alex", submit).into(),
            checkbox,
            button(&last, Some("last")),
        ]);
        assert_eq!(page.send(request(Action::Click, &last)), ["last"]);

        for target in [&Id::unique(), &disabled, &field, &check] {
            let messages = page.send(request(Action::Click, target));
            assert!(messages.is_empty(), "{messages:?}");
            assert!(page.is_focused(&last));
        }
    }

    /// The shell can hold several events for one update. A key that came
    /// before the request still goes to the old focus, and one after it to
    /// the new focus.
    #[test]
    fn a_click_request_keeps_its_place_between_other_events() {
        let [field, first, second] = [(); 3].map(|()| Id::unique());
        let mut page = Page::new(vec![
            plain(field.clone()),
            button(&first, Some("first")),
            button(&second, Some("second")),
        ]);
        page.send(focus_request(&field));

        let messages = page.send_all(&[
            type_x(),
            request(Action::Click, &second),
            type_x(),
            request(Action::Click, &Id::unique()),
            request(Action::Click, &first),
        ]);
        assert_eq!(messages, ["username=alexx", "second", "first"]);
    }

    /// A [`Check`] that publishes its name and its new state.
    fn check(id: &Id, name: &'static str, checked: bool) -> Element<'static, String> {
        let toggle = move |checked| format!("{name}={checked}");
        Check::new(name, id.clone(), checked, Some(toggle)).into()
    }

    fn disabled_check(id: &Id, checked: bool) -> Element<'static, String> {
        Check::new("Off", id.clone(), checked, None::<fn(bool) -> String>).into()
    }

    #[test]
    fn a_click_request_toggles_only_the_target_checkbox() {
        let ids = [(); 3].map(|()| Id::unique());
        let [first, licence, saved] = &ids;
        let mut page = Page::new(vec![
            button(first, Some("first")),
            check(licence, "licence", false),
            check(saved, "saved", true),
        ]);

        for (target, message) in [
            (saved, "saved=false"),
            (licence, "licence=true"),
            (first, "first"),
            (licence, "licence=true"),
        ] {
            assert_eq!(page.send(request(Action::Click, target)), [message]);
            for id in &ids {
                assert_eq!(page.is_focused(id), id == target);
            }
        }
    }

    #[test]
    fn a_click_request_without_an_enabled_checkbox_does_nothing() {
        let [disabled, licence] = [(); 2].map(|()| Id::unique());
        let mut page = Page::new(vec![
            disabled_check(&disabled, false),
            check(&licence, "licence", false),
        ]);
        page.send(focus_request(&licence));

        for target in [&Id::unique(), &disabled] {
            let messages = page.send(request(Action::Click, target));
            assert!(messages.is_empty(), "{messages:?}");
            assert!(page.is_focused(&licence));
        }
    }

    #[test]
    fn enter_and_space_toggle_only_the_focused_checkbox() {
        use keyboard::{key::Named, Key};
        let [licence, saved] = [(); 2].map(|()| Id::unique());
        let mut page = Page::new(vec![
            check(&licence, "licence", false),
            check(&saved, "saved", false),
        ]);
        let keys = [Key::Named(Named::Enter), Key::Character(" ".into())];
        for key in &keys {
            assert!(page.send(press(key.clone(), false)).is_empty());
        }

        page.send(focus_request(&saved));
        for key in &keys {
            assert_eq!(page.send(press(key.clone(), false)), ["saved=true"]);
            // A key that is held down does not toggle again and again.
            assert!(page.send(press(key.clone(), true)).is_empty());
        }
        assert!(page.send(type_x()).is_empty());
        assert!(page.send(press(Key::Named(Named::Tab), false)).is_empty());
        assert!(page.is_focused(&saved));
    }

    /// The text field takes the key first, so the checkbox leaves it alone.
    #[test]
    fn a_checkbox_does_not_act_on_a_captured_key() {
        let [field, licence] = [(); 2].map(|()| Id::unique());
        let mut page = Page::new(vec![
            plain(field.clone()),
            check(&licence, "licence", false),
        ]);
        // Two widgets with the focus, which the page never lets happen.
        struct FocusAll;
        impl Operation for FocusAll {
            fn focusable(
                &mut self,
                _: Option<&Id>,
                _: Rectangle,
                state: &mut dyn operation::Focusable,
            ) {
                state.focus();
            }
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
        }
        page.ui.operate(&page.renderer, &mut FocusAll);
        assert!(page.is_focused(&licence));
        let space = press(keyboard::Key::Character(" ".into()), false);
        assert_eq!(page.send(space), ["username=alex "]);
    }

    #[test]
    fn tab_reaches_an_enabled_checkbox_and_skips_a_disabled_one() {
        let [first, disabled, licence] = [(); 3].map(|()| Id::unique());
        let mut page = Page::new(vec![
            button(&first, Some("first")),
            disabled_check(&disabled, false),
            check(&licence, "licence", false),
        ]);
        page.send(focus_request(&first));
        let ids = [&first, &disabled, &licence];
        let mut step = |forward: bool| {
            let mut next: Box<dyn Operation> = if forward {
                Box::new(operation::focusable::focus_next::<()>())
            } else {
                Box::new(operation::focusable::focus_previous::<()>())
            };
            // The second pass moves the focus, after the first counted.
            loop {
                page.ui.operate(&page.renderer, next.as_mut());
                match next.finish() {
                    operation::Outcome::Chain(chained) => next = chained,
                    _ => break,
                }
            }
            ids.map(|id| page.is_focused(id))
        };
        assert_eq!(step(true), [true, false, false]);
        assert_eq!(step(true), [false, false, true]);
        assert_eq!(step(false), [true, false, false]);
    }

    #[test]
    fn a_focus_request_moves_the_focus_between_a_field_and_a_checkbox() {
        let [field, licence] = [(); 2].map(|()| Id::unique());
        // In both orders: the first one that takes the request captures it.
        for checkbox_first in [false, true] {
            let mut children = vec![plain(field.clone()), check(&licence, "licence", false)];
            if checkbox_first {
                children.reverse();
            }
            let mut page = Page::new(children);
            for (target, focused) in [
                (&licence, [false, true]),
                (&field, [true, false]),
                (&licence, [false, true]),
                (&Id::unique(), [false, false]),
            ] {
                assert!(page.send(focus_request(target)).is_empty());
                assert_eq!(
                    [page.is_focused(&field), page.is_focused(&licence)],
                    focused
                );
            }
        }
    }

    #[test]
    fn a_pointer_click_toggles_once_and_one_outside_clears_the_focus() {
        let [first, licence, disabled] = [(); 3].map(|()| Id::unique());
        let mut page = Page::new(vec![
            button(&first, Some("first")),
            check(&licence, "licence", false),
            disabled_check(&disabled, false),
        ]);
        assert_eq!(page.click_at(&licence), ["licence=true"]);
        assert!(page.click_at(&disabled).is_empty());

        page.send(focus_request(&licence));
        assert_eq!(page.click_at(&licence), ["licence=true"]);
        assert!(page.is_focused(&licence));
        // The button captures the press before the checkbox sees it.
        assert_eq!(page.click_at(&first), ["first"]);
        assert!(!page.is_focused(&licence));
    }

    /// The person toggles with the keyboard: the focus must stay there.
    #[test]
    fn a_checkbox_keeps_its_focus_in_a_rebuild_until_it_is_disabled() {
        for id in [Id::unique(), Id::new("licence")] {
            let mut page = Page::new(vec![check(&id, "licence", false)]);
            page.send(focus_request(&id));
            let mut page = page.rebuild(vec![check(&id, "licence", true)]);
            assert!(page.is_focused(&id));
            let enter = press(keyboard::Key::Named(keyboard::key::Named::Enter), false);
            assert_eq!(page.send(enter), ["licence=false"]);

            let page = page.rebuild(vec![disabled_check(&id, true)]);
            let mut page = page.rebuild(vec![check(&id, "licence", true)]);
            assert!(!page.is_focused(&id));
        }
    }

    #[test]
    fn a_checkbox_is_one_node_with_its_state_and_actions() {
        for checked in [false, true] {
            for enabled in [false, true] {
                let id = Id::unique();
                let element = if enabled {
                    check(&id, "Off", checked)
                } else {
                    disabled_check(&id, checked)
                };
                // `node_of` fails when there is a second node.
                let node = node_of(&element);
                assert_eq!(node.id(), &id.into());
                let node = node.node();
                assert_eq!(node.role(), Role::CheckBox);
                assert_eq!(node.label(), Some("Off"));
                assert_eq!(node.toggled(), Some(Toggled::from(checked)));
                assert_eq!(node.bounds(), Some(Rect::new(0.0, 0.0, 260.0, 32.0)));
                assert_eq!(node.is_disabled(), !enabled);
                assert_eq!(node.supports_action(Action::Focus), enabled);
                assert_eq!(node.supports_action(Action::Click), enabled);
            }
        }
    }

    #[test]
    fn the_focus_of_a_checkbox_is_visible_and_takes_no_space() {
        let id = Id::unique();
        let mut page = Page::new(vec![
            widget::space::vertical().height(20.0).into(),
            check(&id, "licence", true),
        ]);
        let (bounds, before) = (page.nodes(&id)[0].bounds(), page.pixels());
        page.send(focus_request(&id));
        assert_ne!(page.pixels(), before);
        assert_eq!(page.nodes(&id)[0].bounds(), bounds);
    }

    /// The checkboxes of the wizard, in the real pages: the keyboard and a
    /// Click request of the screen reader operate them. The request names the
    /// node of an older frame, so the id must be the same in each one.
    #[test]
    fn the_licence_and_the_recovery_key_checkbox_are_operable() {
        use crate::{Flags, Message, Page as WizardPage, TunaInstaller};
        use cosmic::Application;

        let _lock = crate::daemon_flow_tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        let (mut app, _task) =
            TunaInstaller::init(cosmic::Core::default(), Flags { capture: None });
        app.eula_text = Some("Terms".into());
        app.eula_error = false;
        app.progress.recovery_key = "cbdefghi-jklnrtuv".into();

        type Value = fn(&TunaInstaller) -> bool;
        let pages: [(WizardPage, String, Value); 2] = [
            (
                WizardPage::Eula,
                crate::i18n::tr(crate::ui::copy::EULA_ACCEPT),
                |app| app.eula_accepted,
            ),
            (
                WizardPage::RecoveryKey,
                crate::branding::text("recovery_key_ack"),
                |app| app.recovery_ack,
            ),
        ];
        let mut renderer = renderer();
        for (wizard_page, label, value) in pages {
            app.page = wizard_page;
            let mut cache = Cache::new();
            let mut target = None;
            let enter = press(keyboard::Key::Named(keyboard::key::Named::Enter), false);
            for step in 0..3 {
                let mut ui = UserInterface::build(
                    crate::ui::view(&app),
                    Size::new(1000.0, 700.0),
                    cache,
                    &mut renderer,
                );
                let tree = ui.a11y_nodes(mouse::Cursor::Unavailable);
                let nodes: Vec<_> = tree
                    .root()
                    .iter()
                    .chain(tree.children())
                    .filter(|node| node.node().role() == Role::CheckBox)
                    .collect();
                assert_eq!(nodes.len(), 1, "{wizard_page:?}");
                let node = nodes[0].node();
                assert_eq!(node.label(), Some(label.as_str()));
                assert_eq!(node.toggled(), Some(Toggled::from(value(&app))));
                let id = NodeId::from(nodes[0].id().clone());
                let first = *target.get_or_insert(id);
                assert_eq!(id, first, "the id changed in a rebuild");

                // A Click, then Enter on the focus that the Click left, and
                // then a Click for the node of the first frame.
                let event = if step == 1 {
                    enter.clone()
                } else {
                    request(Action::Click, &Id::from(first.0))
                };
                let mut messages: Vec<Message> = Vec::new();
                let _ = update_interface(
                    &mut ui,
                    &[event],
                    mouse::Cursor::Unavailable,
                    &mut renderer,
                    &mut clipboard::Null,
                    &mut messages,
                );
                assert_eq!(messages.len(), 1, "{wizard_page:?} step {step}");
                cache = ui.into_cache();
                let before = value(&app);
                let _task = app.update(messages.remove(0));
                assert_eq!(value(&app), !before);
            }
        }
    }

    /// A button keeps an old focus too, and Enter would press it. A `Field`
    /// cannot reach it, so the application moves the focus in the window:
    /// this goes through its own `subscription` and `update`.
    #[test]
    fn a_focus_request_moves_the_focus_between_a_field_and_a_button() {
        use crate::{Flags, Message, Page as WizardPage, TunaInstaller};
        use cosmic::iced::futures::{executor::block_on, stream, StreamExt};
        use cosmic::iced::runtime::futures::subscription;
        use cosmic::iced::runtime::{task, Action as RuntimeAction};
        use cosmic::iced::window;
        use cosmic::Application;

        let _lock = crate::daemon_flow_tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        let (mut app, _task) =
            TunaInstaller::init(cosmic::Core::default(), Flags { capture: None });
        app.page = WizardPage::Account;

        let mut renderer = renderer();
        let mut cache = Cache::new();
        let mut ids = None;
        for target in ["Back", "Username", "Password", "Back"] {
            let size = Size::new(1000.0, 700.0);
            let mut ui = UserInterface::build(crate::ui::view(&app), size, cache, &mut renderer);
            let ids = ids.get_or_insert_with(|| {
                let tree = ui.a11y_nodes(mouse::Cursor::Unavailable);
                ["Back", "Username", "Password"].map(|name| {
                    let node = tree
                        .root()
                        .iter()
                        .chain(tree.children())
                        .find(|n| {
                            n.node().supports_action(Action::Focus)
                                && n.node().label() == Some(name)
                        })
                        .unwrap_or_else(|| panic!("no {name}"));
                    (name, Id::from(NodeId::from(node.id().clone()).0 as u64))
                })
            });
            let (_, id) = ids.iter().find(|(name, _)| *name == target).unwrap();
            let request = focus_request(id);

            // The shell gives the event to the widgets, then to the
            // subscriptions, then runs the tasks of the messages.
            let mut messages: Vec<Message> = Vec::new();
            let (_, status) = ui.update(
                std::slice::from_ref(&request),
                mouse::Cursor::Unavailable,
                &mut renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            assert!(messages.is_empty(), "{messages:?}");
            cache = ui.into_cache();
            for recipe in subscription::into_recipes(app.subscription()) {
                let event = subscription::Event::Interaction {
                    window: window::Id::unique(),
                    event: request.clone(),
                    status: status[0],
                };
                messages.extend(block_on(
                    recipe
                        .stream(stream::iter([event]).boxed())
                        .collect::<Vec<_>>(),
                ));
            }
            let tasks: Vec<_> = messages.into_iter().map(|m| app.update(m)).collect();

            let mut ui = UserInterface::build(crate::ui::view(&app), size, cache, &mut renderer);
            for mut actions in tasks.into_iter().filter_map(task::into_stream) {
                while let Some(action) = block_on(actions.next()) {
                    if let RuntimeAction::Widget(mut operation) = action {
                        ui.operate(&renderer, operation.as_mut());
                    }
                }
            }
            let focused = ids
                .iter()
                .filter(|(_, id)| {
                    let mut find = operation::focusable::is_focused(id.clone());
                    ui.operate(&renderer, &mut operation::black_box(&mut find));
                    matches!(find.finish(), operation::Outcome::Some(true))
                })
                .map(|(name, _)| *name)
                .collect::<Vec<_>>();
            assert_eq!(focused, [target]);
            cache = ui.into_cache();
        }
    }
}
