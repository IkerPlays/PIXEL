//! Unite, subtract and intersect shapes.

use crate::doc::{Contour, Node, Point, Shape};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::simplify::SimplifyShape;
use i_overlay::float::single::SingleFloatOverlay;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Unite,
    /// The bottom shape without the others.
    Subtract,
    Intersect,
}

impl Operation {
    pub const ALL: [(&'static str, Operation); 3] = [
        ("Unite", Operation::Unite),
        ("Subtract", Operation::Subtract),
        ("Intersect", Operation::Intersect),
    ];
}

/// Straight pieces that stand for one curve.
const STEPS: u8 = 24;

/// Areas of a shape: each an outline followed by its holes.
type Areas = Vec<Vec<Vec<Point>>>;

fn outline(contour: &Contour) -> Vec<Point> {
    let mut points = Vec::new();
    for [a, b, c, d] in contour.segments() {
        let steps = if a == b && c == d { 1 } else { STEPS };
        for i in 0..steps {
            let t = f32::from(i) / f32::from(steps);
            let u = 1.0 - t;
            let mix = |k: usize| {
                u * u * u * a[k]
                    + 3.0 * u * u * t * b[k]
                    + 3.0 * u * t * t * c[k]
                    + t * t * t * d[k]
            };
            points.push([mix(0), mix(1)]);
        }
    }
    // An open path is filled as if its ends were joined.
    if let (false, Some(last)) = (contour.closed, contour.nodes.last()) {
        points.push(last.at);
    }
    points
}

fn areas(shape: &Shape) -> Areas {
    let rule = if shape.even_odd {
        FillRule::EvenOdd
    } else {
        FillRule::NonZero
    };
    let outlines: Vec<Vec<Point>> = shape.contours.iter().map(outline).collect();
    outlines.simplify_shape(rule)
}

/// The outlines left after applying the operation between the bottom shape and
/// the ones above it. Nothing if no area remains.
pub fn apply(operation: Operation, bottom: &Shape, others: &[&Shape]) -> Vec<Contour> {
    let rule = match operation {
        Operation::Unite => OverlayRule::Union,
        Operation::Subtract => OverlayRule::Difference,
        Operation::Intersect => OverlayRule::Intersect,
    };
    let mut result = areas(bottom);
    for shape in others {
        result = result.overlay(&areas(shape), rule, FillRule::NonZero);
    }
    result
        .into_iter()
        .flatten()
        .map(|points| Contour {
            nodes: points.into_iter().map(Node::corner).collect(),
            closed: true,
        })
        .collect()
}
