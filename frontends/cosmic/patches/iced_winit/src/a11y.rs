use crate::Control;
use crate::clipboard::ControlSender;

use iced_accessibility::A11yTree;
use iced_accessibility::accesskit::{
    ActivationHandler, Node, NodeId, Role, Tree, TreeId, TreeUpdate,
};
use iced_runtime::core;
use iced_runtime::core::id::Internal;
use iced_runtime::core::widget::operation::focusable::find_focused;
use iced_runtime::core::widget::operation::{Operation, Outcome, black_box};

/// Returns the node id of the widget that has keyboard focus.
///
/// `operate` runs the operation on the user interface of one window.
pub(crate) fn focused_node_id(operate: impl FnOnce(&mut dyn Operation)) -> Option<NodeId> {
    let mut find = find_focused();
    operate(&mut black_box(&mut find));

    match find.finish() {
        // A set id names several nodes, and its conversion to a node id panics.
        Outcome::Some(id) if !matches!(id.0, Internal::Set(_)) => Some(NodeId(id.into())),
        _ => None,
    }
}

/// Builds the update for one window.
///
/// `focused` is reported as the focus only when its node is in this update:
/// AccessKit rejects a focus that is not in the tree. The window has the focus
/// otherwise.
pub(crate) fn build_tree_update(
    window_id: u64,
    title: String,
    widget_tree: A11yTree,
    focused: Option<NodeId>,
) -> TreeUpdate {
    let root = NodeId(window_id);
    let mut window = Node::new(Role::Window);
    window.set_label(title);
    window.set_children(
        widget_tree
            .root()
            .iter()
            .map(|node| node.id().clone().into())
            .collect::<Vec<NodeId>>(),
    );

    let mut nodes = vec![(root, window)];
    nodes.extend(Vec::from(widget_tree));
    let focus = focused
        .filter(|focused| nodes.iter().any(|(id, _)| id == focused))
        .unwrap_or(root);
    TreeUpdate {
        tree_id: TreeId::ROOT,
        nodes,
        tree: None,
        focus,
    }
}

pub(super) struct WinitActivationHandler {
    pub(super) sender: ControlSender,
    pub(super) node_id: u64,
    pub(super) title: String,
}

impl ActivationHandler for WinitActivationHandler {
    fn request_initial_tree(&mut self) -> Option<iced_accessibility::accesskit::TreeUpdate> {
        self.sender
            .send_control(Control::AccessibilityEnabled(true));
        let mut node = Node::new(Role::Window);
        node.set_label(self.title.clone());
        let root = NodeId(self.node_id);
        Some(TreeUpdate {
            tree_id: TreeId::ROOT,
            nodes: vec![(root, node)],
            tree: Some(Tree::new(root)),
            focus: root,
        })
    }
}

pub(super) struct WinitActionHandler {
    pub(super) id: core::window::Id,
    pub(super) sender: ControlSender,
}

impl iced_accessibility::accesskit::ActionHandler for WinitActionHandler {
    fn do_action(&mut self, request: iced_accessibility::accesskit::ActionRequest) {
        self.sender
            .send_control(Control::Accessibility(self.id, request));
    }
}

pub(super) struct WinitDeactivationHandler {
    pub(super) sender: ControlSender,
}

impl iced_accessibility::accesskit::DeactivationHandler for WinitDeactivationHandler {
    fn deactivate_accessibility(&mut self) {
        self.sender
            .send_control(Control::AccessibilityEnabled(false));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        WinitActionHandler, WinitActivationHandler, WinitDeactivationHandler, build_tree_update,
        focused_node_id,
    };
    use crate::Control;
    use crate::clipboard::ControlSender;
    use crate::futures::futures::channel::mpsc;
    use iced_accessibility::A11yTree;
    use iced_accessibility::accesskit::{
        Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId,
        Role, TreeId,
    };
    use iced_runtime::core::id::Internal;
    use iced_runtime::core::widget::Id;
    use iced_runtime::core::widget::operation::{Focusable, Operation};
    use iced_runtime::core::{Rectangle, window};
    use std::sync::{Arc, Mutex};
    use winit::event_loop::EventLoopProxy;
    use winit_core::event_loop::EventLoopProxyProvider;

    /// Stands in for the event loop: a wake-up drains the queue, as
    /// `proxy_wake_up` does. A control that is queued after the wake-up, or
    /// without one, never arrives, as on an idle window.
    struct IdleLoop {
        receiver: Mutex<mpsc::UnboundedReceiver<Control>>,
        received: Mutex<Vec<Control>>,
    }

    impl std::fmt::Debug for IdleLoop {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("IdleLoop")
        }
    }

    impl EventLoopProxyProvider for IdleLoop {
        fn wake_up(&self) {
            let mut receiver = self.receiver.lock().unwrap();
            while let Ok(control) = receiver.try_recv() {
                self.received.lock().unwrap().push(control);
            }
        }
    }

    fn idle_loop() -> (ControlSender, Arc<IdleLoop>) {
        let (sender, receiver) = mpsc::unbounded();
        let idle = Arc::new(IdleLoop {
            receiver: Mutex::new(receiver),
            received: Mutex::default(),
        });
        let proxy = EventLoopProxy::new(idle.clone());
        (ControlSender { sender, proxy }, idle)
    }

    #[test]
    fn activation_reaches_an_idle_event_loop() {
        let (sender, idle) = idle_loop();
        let mut handler = WinitActivationHandler {
            sender,
            node_id: 7,
            title: "Installer".to_owned(),
        };

        assert!(handler.request_initial_tree().is_some());

        assert!(matches!(
            idle.received.lock().unwrap().as_slice(),
            [Control::AccessibilityEnabled(true)]
        ));
    }

    #[test]
    fn action_reaches_an_idle_event_loop() {
        let (sender, idle) = idle_loop();
        let window = window::Id::unique();
        let mut handler = WinitActionHandler { id: window, sender };

        handler.do_action(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: NodeId(42),
            data: None,
        });

        assert!(matches!(
            idle.received.lock().unwrap().as_slice(),
            [Control::Accessibility(id, request)]
                if *id == window && request.target_node == NodeId(42)
        ));
    }

    #[test]
    fn deactivation_reaches_an_idle_event_loop() {
        let (sender, idle) = idle_loop();
        let mut handler = WinitDeactivationHandler { sender };

        handler.deactivate_accessibility();

        assert!(matches!(
            idle.received.lock().unwrap().as_slice(),
            [Control::AccessibilityEnabled(false)]
        ));
    }

    #[test]
    fn build_tree_update_includes_widget_nodes() {
        let window_id = NodeId(7);
        let widget_id = NodeId(42);
        let widget_tree = A11yTree::leaf(Node::new(Role::Button), widget_id);

        let update = build_tree_update(7, "Installer".to_owned(), widget_tree, None);

        let (root_id, window) = &update.nodes[0];
        assert_eq!(*root_id, window_id);
        assert_eq!(window.label(), Some("Installer"));
        assert_eq!(window.children(), &[widget_id]);
        assert!(update.nodes.iter().any(|(id, _)| *id == widget_id));
    }

    fn two_buttons() -> A11yTree {
        A11yTree::join(
            [NodeId(42), NodeId(43)]
                .into_iter()
                .map(|id| A11yTree::leaf(Node::new(Role::Button), id)),
        )
    }

    #[test]
    fn build_tree_update_focuses_the_focused_widget() {
        let update = build_tree_update(7, "Installer".to_owned(), two_buttons(), Some(NodeId(43)));

        assert_eq!(update.focus, NodeId(43));
    }

    #[test]
    fn build_tree_update_focuses_the_window_without_a_focused_widget() {
        let update = build_tree_update(7, "Installer".to_owned(), two_buttons(), None);

        assert_eq!(update.focus, NodeId(7));
    }

    #[test]
    fn build_tree_update_focuses_the_window_when_the_focused_widget_is_absent() {
        let update = build_tree_update(7, "Installer".to_owned(), two_buttons(), Some(NodeId(99)));

        assert_eq!(update.focus, NodeId(7));
    }

    struct Widget(bool);

    impl Focusable for Widget {
        fn is_focused(&self) -> bool {
            self.0
        }

        fn focus(&mut self) {
            self.0 = true;
        }

        fn unfocus(&mut self) {
            self.0 = false;
        }
    }

    fn visit(operation: &mut dyn Operation, id: &Id, focused: bool) {
        operation.focusable(Some(id), Rectangle::default(), &mut Widget(focused));
    }

    #[test]
    fn focused_node_id_is_the_node_of_the_focused_widget() {
        let (first, second) = (Id::unique(), Id::new("second"));

        let focused = focused_node_id(|operation| {
            visit(operation, &first, false);
            visit(operation, &second, true);
        });

        assert_eq!(focused, Some(NodeId(u64::from(second))));
    }

    #[test]
    fn focused_node_id_is_none_without_a_usable_focused_widget() {
        let id = Id::unique();
        assert_eq!(
            focused_node_id(|operation| visit(operation, &id, false)),
            None
        );

        // A set id has no node of its own, and its conversion panics.
        let set = Id(Internal::Set(vec![id.0]));
        assert_eq!(
            focused_node_id(|operation| visit(operation, &set, true)),
            None
        );
    }
}
