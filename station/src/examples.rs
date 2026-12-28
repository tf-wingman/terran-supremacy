//! Editable starter diagrams installed only on first launch.
use crate::{Diagram, Id, Kind::*, Library, Link, Node, Project, Route};

type Shape<'a> = (crate::Kind, &'a str, &'a str, f32, f32, &'a str);
type Connection<'a> = (usize, usize, &'a str, &'a str);
fn page(name: &str, nodes: &[Shape], edges: &[Connection]) -> Diagram {
    let mut page = Diagram::new(name);
    for &(kind, label, stack, x, y, note) in nodes {
        let mut n = Node::new(kind, x, y);
        n.label = label.into();
        n.stack = stack.into();
        n.note = note.into();
        page.nodes.push(n);
    }
    for &(a, b, label, note) in edges {
        let mut e = Link::new(page.nodes[a].id, page.nodes[b].id);
        e.label = label.into();
        e.note = note.into();
        page.links.push(e);
    }
    page
}

pub fn atlas() -> Project {
    let checkout = page(
        "Checkout flow",
        &[
            (
                User,
                "Customer",
                "",
                0.,
                0.,
                "Review cart before submitting an order.",
            ),
            (
                App,
                "Cart",
                "Web",
                260.,
                0.,
                "Show totals and let the customer remove items.",
            ),
            (
                Server,
                "Checkout",
                "Rust",
                520.,
                0.,
                "Create an order with an idempotency key.",
            ),
            (
                Decision,
                "Paid?",
                "",
                790.,
                0.,
                "Check the signed payment result.",
            ),
            (
                App,
                "Receipt",
                "Web",
                790.,
                240.,
                "Display the order ID and a summary.",
            ),
            (
                External,
                "Payments",
                "Stripe",
                520.,
                240.,
                "Use a fake provider during local development.",
            ),
            (
                Note,
                "Retry policy",
                "",
                0.,
                225.,
                "Never charge twice. Reuse the order key when retrying.",
            ),
        ],
        &[
            (0, 1, "Add item", ""),
            (1, 2, "Order", "POST /orders"),
            (2, 5, "Charge", ""),
            (5, 3, "Result", ""),
            (3, 4, "Yes", ""),
            (3, 2, "No", "Retry or update payment method."),
        ],
    );
    let infra = page(
        "Infrastructure",
        &[
            (
                Cloud,
                "Edge",
                "CDN",
                0.,
                120.,
                "Cache immutable storefront assets.",
            ),
            (
                Server,
                "Gateway",
                "Proxy",
                260.,
                120.,
                "Route requests to healthy instances.",
            ),
            (
                Worker,
                "Region A",
                "Linux",
                515.,
                0.,
                "Serve checkout requests.",
            ),
            (
                Worker,
                "Region B",
                "Linux",
                515.,
                245.,
                "Take over when region A is unavailable.",
            ),
            (
                Database,
                "Orders",
                "PostgreSQL",
                795.,
                120.,
                "Run daily backups.",
            ),
        ],
        &[
            (0, 1, "TLS", ""),
            (1, 2, "", ""),
            (1, 3, "", ""),
            (2, 4, "SQL", ""),
            (3, 4, "SQL", ""),
        ],
    );
    let mut overview = page(
        "System overview",
        &[
            (
                User,
                "Customer",
                "",
                0.,
                220.,
                "Browse products, manage a cart and review an order.",
            ),
            (
                App,
                "Storefront",
                "Web app",
                245.,
                220.,
                "Show a searchable product list, cart quantities and a checkout button. Provide keyboard navigation.",
            ),
            (
                Server,
                "Orders API",
                "Rust · Axum",
                515.,
                220.,
                "Validate carts, calculate totals and create orders. Reuse an order key on retries to prevent duplicate charges.",
            ),
            (
                Database,
                "PostgreSQL",
                "Database",
                790.,
                220.,
                "Store products, orders and line items. Keep money in integer cents.",
            ),
            (
                Cloud,
                "CloudFront",
                "CDN",
                245.,
                0.,
                "Serve static assets over HTTPS.",
            ),
            (
                Cache,
                "Redis",
                "Cache",
                515.,
                450.,
                "Cache product availability for up to 30 seconds.",
            ),
            (
                External,
                "Payments",
                "Stripe",
                790.,
                450.,
                "Use a local test double. No live charges.",
            ),
        ],
        &[
            (0, 1, "HTTPS", "Browse the catalog."),
            (
                1,
                2,
                "REST",
                "Send line items to POST /orders and receive a receipt.",
            ),
            (
                2,
                3,
                "SQL",
                "Save the order and line items in one transaction.",
            ),
            (1, 4, "Assets", "Fetch product photos."),
            (2, 5, "Cache", "Invalidate after a sale."),
            (
                2,
                6,
                "Charge",
                "Use a unique idempotency key for each order.",
            ),
        ],
    );
    overview.nodes[2].detail = Some(checkout.id);
    overview.nodes[4].detail = Some(infra.id);
    overview.links[5].route = Route::Curve;
    Project {
        id: Id::now_v7(),
        name: "Atlas Commerce".into(),
        diagrams: vec![overview, checkout, infra],
    }
}

/// A small project with a concrete, testable first assignment.
pub fn checklist() -> Project {
    let d = page(
        "Master diagram",
        &[
            (
                User,
                "Operator",
                "",
                0.,
                0.,
                "Add a launch task, mark it complete and remove it.",
            ),
            (
                App,
                "Launch checklist",
                "HTML · CSS · JavaScript",
                285.,
                0.,
                "Build a single-page checklist in index.html with a text field, Add button, checkboxes, remove buttons and a remaining count. Start empty and reject blank tasks. No dependencies or network. Keep state in memory.",
            ),
            (
                Note,
                "Acceptance",
                "",
                590.,
                0.,
                "Enter two tasks. Complete the first and remove the second. The counter must read 0 remaining.",
            ),
        ],
        &[
            (0, 1, "Edits", "Enter should submit the task."),
            (1, 2, "Verify", "Use accessible labels."),
        ],
    );
    Project {
        id: Id::now_v7(),
        name: "Launch checklist".into(),
        diagrams: vec![d],
    }
}
pub fn library() -> Library {
    Library {
        revision: 0,
        projects: vec![atlas(), checklist()],
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn examples_are_valid_and_editable() {
        let lib = super::library();
        lib.validate().unwrap();
        for p in lib.projects {
            let exported = crate::interchange::drawio(&p);
            assert_eq!(crate::interchange::from_drawio(&exported).unwrap(), p);
        }
    }
}
