//! The connector's meaning is independent of its route through the diagram.
use crate::{Arrows, Link, position};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LinkKind {
    #[default]
    Bridge,
    Signal,
    Reference,
    Relationship,
    Message,
    Reply,
}

impl LinkKind {
    pub const ALL: [Self; 6] = [
        Self::Bridge,
        Self::Signal,
        Self::Reference,
        Self::Relationship,
        Self::Message,
        Self::Reply,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Bridge => "Bridge",
            Self::Signal => "Signal",
            Self::Reference => "Reference",
            Self::Relationship => "Relationship",
            Self::Message => "Message",
            Self::Reply => "Reply",
        }
    }

    pub fn dashed(self) -> bool {
        matches!(self, Self::Signal | Self::Reference | Self::Reply)
    }

    pub fn sequence(self) -> bool {
        matches!(self, Self::Message | Self::Reply)
    }

    pub(crate) fn is_bridge(&self) -> bool {
        *self == Self::Bridge
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cardinality {
    One,
    Optional,
    Many,
    OneOrMore,
}

impl Cardinality {
    pub const ALL: [Self; 4] = [Self::One, Self::Optional, Self::Many, Self::OneOrMore];

    pub fn symbol(self) -> &'static str {
        match self {
            Self::One => "1",
            Self::Optional => "0..1",
            Self::Many => "0..*",
            Self::OneOrMore => "1..*",
        }
    }
}

/// Anchors are fractions of the node rectangle. Intermediate waypoints are
/// absolute diagram coordinates. A label's offset is relative to the midpoint
/// along the route, so translating a selection never moves its labels twice.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trace {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<[f32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub via: Vec<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<[f32; 2]>,
}

impl Trace {
    pub fn is_empty(&self) -> bool {
        self.start.is_none() && self.end.is_none() && self.via.is_empty() && self.label.is_none()
    }
}

impl Link {
    pub fn set_kind(&mut self, kind: LinkKind) {
        if kind == self.kind {
            return;
        }
        self.kind = kind;
        self.cardinality =
            (kind == LinkKind::Relationship).then_some([Cardinality::One, Cardinality::Many]);
        self.arrows = if matches!(kind, LinkKind::Reference | LinkKind::Relationship) {
            Arrows::None
        } else {
            Arrows::Forward
        };
    }

    pub fn reverse(&mut self) {
        std::mem::swap(&mut self.from, &mut self.to);
        std::mem::swap(&mut self.from_port, &mut self.to_port);
        std::mem::swap(&mut self.trace.start, &mut self.trace.end);
        self.trace.via.reverse();
        if let Some(ends) = &mut self.cardinality {
            ends.swap(0, 1)
        }
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        for q in self.trace.via.iter_mut().chain(self.bend.iter_mut()) {
            q[0] += dx;
            q[1] += dy;
        }
    }

    pub(crate) fn valid_notation(&self) -> bool {
        let t = &self.trace;
        (self.kind == LinkKind::Relationship) == self.cardinality.is_some()
            && (self.cardinality.is_none() || self.arrows == Arrows::None)
            && t.via.len() <= 256
            && t.via
                .iter()
                .chain(t.label.iter())
                .flatten()
                .copied()
                .all(position)
            && t.start
                .iter()
                .chain(t.end.iter())
                .flatten()
                .all(|v| (0. ..=1.).contains(v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Id;

    #[test]
    fn reversing_swaps_arity_and_custom_attachments() {
        let mut e = Link::new(Id::now_v7(), Id::now_v7());
        e.set_kind(LinkKind::Relationship);
        e.trace.start = Some([0.1, 1.]);
        e.trace.via = vec![[5., 6.], [10., 6.]];
        e.trace.label = Some([1., 4.]);
        let original = e.clone();
        e.reverse();
        assert_eq!(e.trace.end, Some([0.1, 1.]));
        assert_eq!(e.cardinality, Some([Cardinality::Many, Cardinality::One]));
        assert_eq!(e.trace.via[0], [10., 6.]);
        e.reverse();
        assert_eq!(e, original);
        e.translate(3., -1.);
        assert_eq!(e.trace.via, [[8., 5.], [13., 5.]]);
        assert_eq!(e.trace.label, original.trace.label);
        assert!(e.valid_notation());
        e.trace.start = Some([2., 0.]);
        assert!(!e.valid_notation());
        e.trace.start = None;
        e.trace.via = vec![[1., 0.]; 257];
        assert!(!e.valid_notation());
    }
}
