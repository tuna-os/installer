use crate::Control;
use crate::futures::futures::channel::mpsc;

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
    pub(super) proxy: mpsc::UnboundedSender<Control>,
    pub(super) node_id: u64,
    pub(super) title: String,
}

impl ActivationHandler for WinitActivationHandler {
    fn request_initial_tree(&mut self) -> Option<iced_accessibility::accesskit::TreeUpdate> {
        let _ = self
            .proxy
            .unbounded_send(Control::AccessibilityEnabled(true));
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
    pub(super) proxy: mpsc::UnboundedSender<Control>,
}

impl iced_accessibility::accesskit::ActionHandler for WinitActionHandler {
    fn do_action(&mut self, request: iced_accessibility::accesskit::ActionRequest) {
        let _ = self
            .proxy
            .unbounded_send(Control::Accessibility(self.id, request));
    }
}

pub(super) struct WinitDeactivationHandler {
    pub(super) proxy: mpsc::UnboundedSender<Control>,
}

impl iced_accessibility::accesskit::DeactivationHandler for WinitDeactivationHandler {
    fn deactivate_accessibility(&mut self) {
        let _ = self
            .proxy
            .unbounded_send(Control::AccessibilityEnabled(false));
    }
}

#[cfg(test)]
mod tests {
    use super::build_tree_update;
    use iced_accessibility::A11yTree;
    use iced_accessibility::accesskit::{Node, NodeId, Role};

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
