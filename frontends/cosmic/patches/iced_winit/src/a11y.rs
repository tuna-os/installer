use crate::Control;
use crate::clipboard::ControlSender;

use iced_accessibility::A11yTree;
use iced_accessibility::accesskit::{
    ActivationHandler, Node, NodeId, Role, Tree, TreeId, TreeUpdate,
};
use iced_runtime::core;

pub(crate) fn build_tree_update(
    window_id: u64,
    title: String,
    widget_tree: A11yTree,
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
    TreeUpdate {
        tree_id: TreeId::ROOT,
        nodes,
        tree: None,
        focus: root,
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
    };
    use crate::Control;
    use crate::clipboard::ControlSender;
    use crate::futures::futures::channel::mpsc;
    use iced_accessibility::A11yTree;
    use iced_accessibility::accesskit::{
        Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId,
        Role, TreeId,
    };
    use iced_runtime::core::window;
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

        let update = build_tree_update(7, "Installer".to_owned(), widget_tree);

        let (root_id, window) = &update.nodes[0];
        assert_eq!(*root_id, window_id);
        assert_eq!(window.label(), Some("Installer"));
        assert_eq!(window.children(), &[widget_id]);
        assert!(update.nodes.iter().any(|(id, _)| *id == widget_id));
    }
}
