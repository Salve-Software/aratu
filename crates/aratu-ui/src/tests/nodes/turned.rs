//! Scroll elements that are described again while their content is on its way.

use crate::host::testing;
use crate::{
    Element, Headless, Node, Rgba, Spring, column, horizontal_scroll, row, scroll, signal,
};

type Kind = fn() -> Element;

const SLOW: Spring = Spring::new(2.0, 1.0);

fn boxes_in(list: Node) -> Vec<Node> {
    let one = || row().size(60.0, 60.0).shrink(0.0).background(Rgba::BLACK);
    let boxes: Vec<_> = (0..5)
        .map(|_| Node::new(one().animate_layout(SLOW)))
        .collect();
    for one in &boxes {
        list.append(*one);
    }
    boxes
}

fn painted(node: Node) -> [f32; 2] {
    let frame = testing::painted_frame(node);
    [frame.x, frame.y]
}

fn clips() -> Element {
    column().clip()
}

#[test]
fn an_end_on_its_way_nearer_gets_there_though_the_element_is_described_again() {
    let (sideways, down) = ([-140.0, 0.0], [0.0, -140.0]);
    let start = [0.0, 0.0];
    let cases: [(Kind, Kind, bool, [f32; 2]); 6] = [
        (horizontal_scroll, horizontal_scroll, true, sideways),
        (horizontal_scroll, scroll, false, start),
        (horizontal_scroll, clips, false, start),
        (scroll, scroll, true, down),
        (scroll, horizontal_scroll, false, start),
        (scroll, clips, true, start),
    ];
    for (at, (was, is, goes_on, end)) in cases.into_iter().enumerate() {
        let list = Node::new(was().size(100.0, 100.0).position(signal(9_999.0)));
        let boxes = boxes_in(list);
        let mut app = Headless::new(300.0, 300.0, 1.0, move || column().node(list));
        app.settle();
        boxes[0].remove();
        app.advance(0.05);
        let before = painted(boxes[1]);
        assert!(before[0].min(before[1]) < -170.0, "case {at}: {before:?}");
        list.describe(is().size(100.0, 100.0));
        app.advance(0.01);
        let after = painted(boxes[1]);
        let apart = (after[0] - before[0]).hypot(after[1] - before[1]);
        assert!(
            !goes_on || apart < 5.0,
            "case {at}: {before:?} to {after:?}"
        );
        app.settle();
        assert_eq!(painted(boxes[1]), end, "case {at}");
    }
}

#[test]
fn what_a_finger_pulls_goes_on_though_the_element_is_described_again() {
    for is_elastic in [true, false] {
        let pulled = signal(0.0);
        let look = move || {
            let list = scroll().size(100.0, 100.0).overscroll(is_elastic);
            list.pull(pulled)
        };
        let list = Node::new(look());
        let boxes = boxes_in(list);
        let mut app = Headless::new(300.0, 300.0, 1.0, move || column().node(list));
        app.press([50.0, 10.0]);
        app.move_finger([50.0, 90.0], 0.2);
        let before = (painted(boxes[0]), pulled.get());
        assert!(before.1 > 20.0, "{before:?}");
        list.describe(look());
        app.advance(0.05);
        assert_eq!((painted(boxes[0]), pulled.get()), before);
        app.move_finger([50.0, 95.0], 0.1);
        assert!(pulled.get() > before.1, "{} of {before:?}", pulled.get());
        app.lift();
        app.settle();
        assert_eq!((painted(boxes[0]), pulled.get()), ([0.0, 0.0], 0.0));
    }
}
