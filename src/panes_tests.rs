use super::*;

fn area() -> Bounds<Pixels> {
    Bounds::new(point(px(0.0), px(0.0)), size(px(1001.0), px(601.0)))
}

/// Each pane as left, top, width and height.
fn shown(panes: &Panes) -> Vec<(PaneId, [f32; 4])> {
    let layout = panes.layout(area());
    let numbers =
        |it: Bounds<Pixels>| [it.left(), it.top(), it.size.width, it.size.height].map(f32::from);
    layout
        .panes
        .iter()
        .map(|(id, it)| (*id, numbers(*it)))
        .collect()
}

/// Pane 1 on the left, with 2 above 3 on the right.
fn three() -> Panes {
    let mut panes = Panes::new(1);
    assert!(panes.split(Axis::Across, 2, area()));
    assert!(panes.split(Axis::Down, 3, area()));
    panes
}

#[test]
fn one_pane_fills_the_tab() {
    let panes = Panes::new(1);
    assert_eq!(shown(&panes), [(1, [0.0, 0.0, 1001.0, 601.0])]);
    assert!(panes.layout(area()).dividers.is_empty());
    assert!(!panes.is_split());
}

#[test]
fn splitting_halves_the_active_pane() {
    let panes = three();
    assert_eq!(panes.active(), 3);
    assert_eq!(
        shown(&panes),
        [
            (1, [0.0, 0.0, 500.0, 601.0]),
            (2, [501.0, 0.0, 500.0, 300.0]),
            (3, [501.0, 301.0, 500.0, 300.0]),
        ]
    );
}

#[test]
fn splitting_the_same_way_makes_neighbors() {
    let mut panes = Panes::new(1);
    panes.split(Axis::Across, 2, area());
    panes.activate(1);
    panes.split(Axis::Across, 3, area());
    let order: Vec<_> = shown(&panes).iter().map(|(id, _)| *id).collect();
    assert_eq!(order, [1, 3, 2]);
    assert!(matches!(&panes.root, Node::Split { children, .. } if children.len() == 3));
}

#[test]
fn panes_and_lines_cover_everything_exactly() {
    let mut panes = Panes::new(0);
    for id in 1..7 {
        let axis = if id % 3 == 0 {
            Axis::Down
        } else {
            Axis::Across
        };
        panes.split(axis, id, area());
        panes.activate(id / 2);
    }
    for width in 700..760 {
        let area = Bounds::new(point(px(7.0), px(3.0)), size(px(width as f32), px(500.0)));
        let layout = panes.layout(area);
        let size_of = |it: &Bounds<Pixels>| f32::from(it.size.width) * f32::from(it.size.height);
        let covered: f32 = layout.panes.iter().map(|(_, it)| size_of(it)).sum();
        let lines: f32 = layout.dividers.iter().map(|it| size_of(&it.line)).sum();
        assert_eq!(covered + lines, size_of(&area));
    }
}

#[test]
fn there_is_a_smallest_pane() {
    let mut panes = Panes::new(0);
    let mut splits = 0;
    while panes.split(Axis::Down, splits + 1, area()) {
        splits += 1;
    }
    assert_eq!(splits, 2);
    // Failing to split changes nothing.
    assert_eq!(panes.active(), 2);
    assert_eq!(shown(&panes).len(), 3);
}

#[test]
fn closing_gives_the_space_to_a_neighbor() {
    let mut panes = three();
    assert!(panes.close(3));
    assert_eq!(panes.active(), 2);
    assert_eq!(shown(&panes)[1], (2, [501.0, 0.0, 500.0, 601.0]));
    // One that isn't active closes without moving the focus.
    assert!(panes.close(1));
    assert_eq!((panes.active(), panes.is_split()), (2, false));
    assert_eq!(shown(&panes), [(2, [0.0, 0.0, 1001.0, 601.0])]);
    // The last one is the tab's to close.
    assert!(!panes.close(2));
    assert!(!three().close(9));
}

#[test]
fn closing_leaves_no_splits_inside_splits() {
    // 1 beside (2 above (3 beside 4)): without 2, there are three side by side.
    let mut panes = three();
    panes.split(Axis::Across, 4, area());
    panes.close(2);
    assert!(matches!(&panes.root, Node::Split { children, .. } if children.len() == 3));
    let widths: Vec<_> = shown(&panes).iter().map(|(_, it)| it[2]).collect();
    assert_eq!(widths, [500.0, 249.0, 250.0]);
}

#[test]
fn moving_between_panes() {
    let mut panes = three();
    for (from, side, to) in [
        (1, Side::Right, Some(2)),
        (1, Side::Left, None),
        (1, Side::Up, None),
        (2, Side::Down, Some(3)),
        (2, Side::Left, Some(1)),
        (3, Side::Up, Some(2)),
        (3, Side::Left, Some(1)),
        (3, Side::Right, None),
    ] {
        panes.activate(from);
        assert_eq!(panes.neighbor(side, area()), to, "{side:?} of {from}");
    }
    // The one that shares more of the edge wins.
    let divider = panes.layout(area()).dividers[1].clone();
    panes.drag(&divider, point(px(0.0), px(100.0)));
    panes.activate(1);
    assert_eq!(panes.neighbor(Side::Right, area()), Some(3));
}

#[test]
fn dragging_a_divider_resizes_only_its_neighbors() {
    let mut panes = Panes::new(1);
    panes.split(Axis::Across, 2, area());
    panes.split(Axis::Across, 3, area());
    let widths = |panes: &Panes| -> Vec<f32> { shown(panes).iter().map(|(_, it)| it[2]).collect() };
    let before = widths(&panes);
    let divider = |panes: &Panes, index: usize| panes.layout(area()).dividers[index].clone();

    let first = divider(&panes, 0);
    panes.drag(&first, point(px(300.5), px(50.0)));
    let after = widths(&panes);
    assert_eq!(after[0], 300.0);
    assert_eq!(after[2], before[2]);
    // It stops short of squashing either one, wherever the mouse goes.
    panes.drag(&first, point(px(-500.0), px(0.0)));
    assert_eq!(widths(&panes)[0], f32::from(MIN_WIDTH));
    let first = divider(&panes, 0);
    panes.drag(&first, point(px(5000.0), px(0.0)));
    assert!((widths(&panes)[1] - f32::from(MIN_WIDTH)).abs() <= 1.0);

    panes.even_out(&first);
    let even = widths(&panes);
    assert!(
        even.iter().all(|width| (width - even[0]).abs() <= 1.0),
        "{even:?}"
    );
}

#[test]
fn a_divider_that_no_longer_exists_is_ignored() {
    let mut panes = three();
    let nested = panes.layout(area()).dividers[1].clone();
    panes.close(3);
    let before = panes.clone();
    panes.drag(&nested, point(px(10.0), px(10.0)));
    panes.even_out(&nested);
    assert_eq!(panes, before);
}

#[test]
fn only_a_pane_that_is_here_can_be_active() {
    let mut panes = three();
    assert!(!panes.activate(3));
    assert!(!panes.activate(9));
    assert!(panes.activate(1));
    assert_eq!(panes.active(), 1);
}

#[test]
fn panes_can_be_written_down_and_named_again() {
    let area = Bounds::new(point(px(0.0), px(0.0)), size(px(1000.0), px(800.0)));
    let mut panes = Panes::new(1);
    assert!(panes.split(Axis::Across, 2, area) && panes.split(Axis::Down, 3, area));
    assert_eq!(panes.ids(), [1, 2, 3]);
    let text = serde_json::to_string(&panes).unwrap();
    let again: Panes = serde_json::from_str(&text).unwrap();
    assert_eq!(again, panes);

    let names = HashMap::from([(1, 11), (2, 12), (3, 13)]);
    let renamed = again.renamed(&names);
    assert_eq!((renamed.ids(), renamed.active()), (vec![11, 12, 13], 13));
    let bounds = |panes: &Panes| {
        let panes = panes.layout(area).panes.into_iter();
        panes.map(|(_, bounds)| bounds).collect::<Vec<_>>()
    };
    assert_eq!(bounds(&renamed), bounds(&panes));
}
