//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island};
use smooth_core::layout::{fit_apps, grow, row, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
pub const TOP_HANDLE: (f32, f32) = (64.0, 12.0);

pub fn dock_edge(st: &State) -> Edge {
    if st.cfg.bar.split { Edge::Bottom } else { st.cfg.bar.edge }
}

pub fn belongs_at_top(i: Island) -> bool {
    matches!(i, Island::Status | Island::Pill)
}

pub fn island_edge(st: &State, i: Island) -> Edge {
    if st.cfg.bar.split && belongs_at_top(i) { Edge::Top } else { dock_edge(st) }
}

pub fn anchor_edge(st: &State, ctx: Ctx, y: f32) -> Edge {
    if st.cfg.bar.split && y < ctx.h / 2.0 { Edge::Top } else { dock_edge(st) }
}

pub fn top_handle(ctx: Ctx) -> Rect {
    rect(((ctx.w - TOP_HANDLE.0) / 2.0).round(), 0.0, TOP_HANDLE.0, TOP_HANDLE.1)
}

pub fn dock_handle(ctx: Ctx) -> Rect {
    top_handle(ctx).offset(0.0, ctx.h - TOP_HANDLE.1)
}

/// The top row stays underneath the handle and opens into the screen.
pub fn top_islands(st: &State, sh: &Shared, ctx: Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let mut items = [Island::Status, Island::Pill].map(|kind| Item { kind, w: bar::size(st, sh, ctx, kind).0 });
    let room = (ctx.w - MARGIN * 2.0 - GAP).max(1.0);
    let scale = (room / (items[0].w + items[1].w)).min(1.0);
    for item in &mut items {
        item.w *= scale;
    }
    let y = top_handle(ctx).bottom() + GAP;
    let mut places = row(&items, ctx.w, GAP);
    if let Some((i, (w, _))) = grown.filter(|(i, _)| belongs_at_top(*i)) {
        places = grow(&places, i, w, 0.5, ctx.w, GAP, MARGIN);
    }
    places
        .into_iter()
        .map(|p| {
            let h = grown.filter(|(i, _)| *i == p.kind).map_or_else(|| bar::size(st, sh, ctx, p.kind).1, |(_, (_, h))| h);
            (p.kind, rect(p.x, y, p.w, h.min((ctx.h - y - strip_height(Edge::Bottom)).max(1.0))))
        })
        .collect()
}
/// The bar touches the bottom edge. The top bar keeps its inset.
pub fn edge_inset(edge: Edge) -> f32 {
    match edge {
        Edge::Bottom => 0.0,
        Edge::Top => MARGIN,
    }
}

/// The strip kept free for the bar, with room above it for its rim.
pub fn strip_height(edge: Edge) -> f32 {
    bar::PILL_H + edge_inset(edge) + 4.0
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let order = &st.cfg.bar.order;
    let centre = if st.cfg.bar.split { Island::Apps } else { Island::Pill };
    let mid = order.iter().position(|i| *i == centre).unwrap_or(0);
    let mut items: Vec<_> = order.iter().filter(|i| !st.cfg.bar.split || !belongs_at_top(**i)).map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
    // Keep the user's position in the order even when all favourite apps are closed.
    items.retain(|i| i.kind != Island::Tray || i.w > 0.0);
    // The apps take what the others leave.
    let n = st.tasks_on(ctx.monitor).len();
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let (least, room) = (10.0 + bar::SLOT, ctx.w - MARGIN * 2.0 - others);
        ctx.apps = fit_apps(n, bar::SLOT, least, room);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    let mut placed = row(&items, ctx.w, GAP);
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
    }
    let bottom = dock_edge(st) == Edge::Bottom;
    let inset = edge_inset(dock_edge(st));
    let place = |p: Placed<Island>| {
        let rest = if p.kind == Island::Pill { bar::PILL_H } else { bar::H };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ if p.kind == Island::Pill => bar::pill_height(st),
            _ => bar::H,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { ctx.h - inset - h } else { inset + (bar::PILL_H - rest) / 2.0 }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

/// Keep the whole row clear, even when a notification makes the pill taller.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let gap = if st.cfg.bar.magnify { 16.0 } else { 10.0 };
    let edge = anchor_edge(st, ctx, from.cy());
    let inset = if st.cfg.bar.split && edge == Edge::Top {
        top_handle(ctx).bottom() + GAP + bar::pill_height(st) + gap
    } else if st.cfg.bar.split {
        strip_height(edge) + gap
    } else {
        edge_inset(edge) + bar::pill_height(st) + gap
    };
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let edge = anchor_edge(st, ctx, from.cy());
    let bottom = ctx.h - edge_inset(edge) - bar::PILL_H;
    let y = if edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(MARGIN + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let edge = anchor_edge(st, ctx, y);
    let bottom = edge == Edge::Bottom;
    let strip = strip_height(edge);
    if if bottom { y > ctx.h - strip } else { y < strip } {
        return above(st, ctx, rect(x, if bottom { ctx.h - strip } else { strip }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None };
        (Ctx { apps: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                    assert_eq!(r.bottom(), h, "{i:?} should meet the bottom edge");
                }
            }
        }
    }

    #[test]
    fn split_bar_keeps_only_status_and_media_behind_the_top_handle() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1366.0, 768.0);
        st.cfg.bar.split = true;
        st.cfg.bar.edge = Edge::Top;
        let dock = islands(&st, &sh, &mut ctx, None);
        assert!(dock.iter().any(|(i, _)| *i == Island::Apps));
        assert!(dock.iter().all(|(i, r)| !belongs_at_top(*i) && r.bottom() == ctx.h));
        let handle = top_handle(ctx);
        assert_eq!(handle.y, 0.0);
        let bottom_handle = dock_handle(ctx);
        assert_eq!(bottom_handle.bottom(), ctx.h);
        assert_eq!(bottom_handle.cx(), handle.cx());
        let opened = top_islands(&st, &sh, ctx, None);
        assert_eq!(opened.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [Island::Status, Island::Pill]);
        assert!(opened.iter().all(|(_, r)| r.y >= handle.bottom() + GAP && r.bottom() < ctx.h / 2.0));
        let start = popover(&st, ctx, dock.iter().find(|(i, _)| *i == Island::Apps).unwrap().1, (640.0, 500.0));
        assert!(start.bottom() < dock.iter().find(|(i, _)| *i == Island::Apps).unwrap().1.y);
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - bar::PILL_H - 10.0);
        }
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = Island::ALL.to_vec();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
