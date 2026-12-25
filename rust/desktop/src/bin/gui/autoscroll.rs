//! Прокрутка по СКМ: область выбирается под точкой нажатия, не под движущимся курсором.
use eframe::egui::{
    self, scroll_area::ScrollAreaOutput, Color32, Context, Event, Id, Key, PointerButton, Pos2,
    RawInput, ScrollArea, Ui, Vec2,
};

const DEAD_ZONE: f32 = 9.0;

#[derive(Clone, Copy)]
struct Anchor {
    origin: Pos2,
    target: Option<Id>,
    seen: bool,
    dragging: bool,
}

fn key() -> Id {
    Id::unique("middle-button-scroll")
}

fn anchor(ctx: &Context) -> Option<Anchor> {
    ctx.data(|d| d.get_temp(key()))
}

pub(super) fn input(ctx: &Context, input: &mut RawInput) {
    let mut active = anchor(ctx);
    // Забираем останавливающий клик до обработки кнопками и полями под курсором.
    input.events.retain(|event| {
        match event {
            Event::PointerButton {
                pos,
                button: PointerButton::Middle,
                pressed,
                ..
            } => {
                if *pressed {
                    active = if active.is_some() {
                        None
                    } else {
                        Some(Anchor {
                            origin: *pos,
                            target: None,
                            seen: false,
                            dragging: false,
                        })
                    };
                } else if active.is_some_and(|a| a.dragging) {
                    active = None;
                }
                return false;
            }
            Event::PointerMoved(pos) => {
                if let Some(a) = &mut active {
                    a.dragging |= (pos.y - a.origin.y).abs() > DEAD_ZONE;
                }
            }
            Event::PointerButton { pressed: true, .. }
            | Event::Key {
                key: Key::Escape,
                pressed: true,
                ..
            } if active.is_some() => {
                active = None;
                return false;
            }
            Event::PointerGone | Event::MouseWheel { .. } | Event::WindowFocused(false) => {
                active = None;
            }
            _ => {}
        }
        true
    });
    ctx.data_mut(|d| {
        if let Some(a) = active.filter(|_| input.focused) {
            d.insert_temp(key(), a);
        } else {
            d.remove::<Anchor>(key());
        }
    });
}

pub(super) trait AutoScroll {
    fn show_auto<R>(self, ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> R) -> ScrollAreaOutput<R>;
}

impl AutoScroll for ScrollArea {
    fn show_auto<R>(self, ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> R) -> ScrollAreaOutput<R> {
        let Some(a) = anchor(ui.ctx()) else {
            return self.show(ui, draw);
        };
        if !ui.is_enabled()
            || ui.ctx().layer_id_at(a.origin) != Some(ui.layer_id())
            || !ui.clip_rect().contains(a.origin)
        {
            return self.show(ui, draw);
        }
        let mut target = None;
        let out = self.animated(false).show_viewport(ui, |content, viewport| {
            let result = draw(content);
            target = Some(content.scope_id());
            if a.target == target
                && content.clip_rect().contains(a.origin)
                && content.ctx().current_pass_index() == 0
            {
                let dy =
                    content.input(|i| i.pointer.hover_pos().unwrap_or(a.origin).y - a.origin.y);
                let distance = (dy.abs() - DEAD_ZONE).max(0.0);
                let speed = (distance * (4.0 + distance * 0.06)).min(2400.0);
                let dt = content.input(|i| i.stable_dt.min(0.05));
                let limit = (content.min_size().y - viewport.height()).max(0.0);
                let next = (viewport.top() + dy.signum() * speed * dt).clamp(0.0, limit);
                if next != viewport.top() {
                    content.scroll_with_delta(Vec2::new(0.0, viewport.top() - next));
                    content.ctx().request_repaint();
                }
            }
            result
        });
        if out.content_size.y > out.inner_rect.height()
            && out.inner_rect.contains(a.origin)
            && anchor(ui.ctx()).is_some_and(|current| {
                !current.seen && (current.target.is_none() || current.target == target)
            })
        {
            ui.ctx().data_mut(|d| {
                d.insert_temp(
                    key(),
                    Anchor {
                        target,
                        seen: true,
                        ..a
                    },
                )
            });
            if a.target.is_none() {
                ui.ctx().request_repaint();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn middle(pressed: bool) -> Event {
        Event::PointerButton {
            pos: pos2(60.0, 60.0),
            button: PointerButton::Middle,
            pressed,
            modifiers: Default::default(),
        }
    }

    fn frame(ctx: &Context, events: Vec<Event>) -> f32 {
        let mut raw = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(360.0, 300.0),
            )),
            events,
            ..Default::default()
        };
        input(ctx, &mut raw);
        let mut y = 0.0;
        let mut output = ctx.run_ui(raw, |ui| {
            let out = ScrollArea::vertical()
                .max_height(120.0)
                .show_auto(ui, |ui| {
                    ui.set_min_size(Vec2::new(250.0, 1500.0));
                });
            y = out.state.clamped_offset().y;
            finish(ctx);
        });
        output.textures_delta.clear();
        y
    }

    #[test]
    fn autoscroll_click_continues_outside_list_and_reverses() {
        let ctx = Context::default();
        frame(&ctx, vec![]);
        frame(&ctx, vec![middle(true), middle(false)]);
        assert_eq!(
            frame(&ctx, vec![Event::PointerMoved(pos2(80.0, 65.0))]),
            0.0
        );
        let first = frame(&ctx, vec![Event::PointerMoved(pos2(80.0, 200.0))]);
        assert!(first > 0.0);
        let second = frame(&ctx, vec![]);
        assert!(second > first);
        let back = frame(&ctx, vec![Event::PointerMoved(pos2(80.0, 10.0))]);
        assert!(back < second);
        assert_eq!(frame(&ctx, vec![middle(true), middle(false)]), back);
        assert!(anchor(&ctx).is_none());
    }

    #[test]
    fn autoscroll_cancel_consumes_escape_or_click() {
        let ctx = Context::default();
        frame(&ctx, vec![]);
        for cancel in [
            Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            },
            Event::PointerButton {
                pos: pos2(20.0, 20.0),
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ] {
            frame(&ctx, vec![middle(true), middle(false)]);
            assert!(anchor(&ctx).is_some());
            let mut raw = RawInput {
                events: vec![cancel],
                ..Default::default()
            };
            input(&ctx, &mut raw);
            assert!(raw.events.is_empty());
            assert!(anchor(&ctx).is_none());
        }
    }

    #[test]
    fn autoscroll_hold_stops_on_release() {
        let ctx = Context::default();
        frame(&ctx, vec![]);
        frame(&ctx, vec![middle(true)]);
        let y = frame(&ctx, vec![Event::PointerMoved(pos2(60.0, 115.0))]);
        assert!(y > 0.0);
        assert_eq!(frame(&ctx, vec![middle(false)]), y);
        assert!(anchor(&ctx).is_none());
    }
}

pub(super) fn finish(ctx: &Context) {
    let Some(a) = anchor(ctx) else { return };
    if !a.seen {
        ctx.data_mut(|d| d.remove::<Anchor>(key()));
        return;
    }
    ctx.data_mut(|d| d.insert_temp(key(), Anchor { seen: false, ..a }));
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, key()));
    let p = a.origin;
    painter.circle(
        p,
        DEAD_ZONE,
        Color32::WHITE,
        egui::Stroke::new(1.0, Color32::BLACK),
    );
    painter.circle_filled(p, 1.4, Color32::BLACK);
    for sign in [-1.0, 1.0] {
        painter.add(egui::Shape::convex_polygon(
            vec![
                p + Vec2::new(-3.0, sign * 3.0),
                p + Vec2::new(3.0, sign * 3.0),
                p + Vec2::new(0.0, sign * 6.5),
            ],
            Color32::BLACK,
            egui::Stroke::NONE,
        ));
    }
}
