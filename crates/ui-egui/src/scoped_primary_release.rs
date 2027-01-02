// A passive, caller-scoped witness for Craft's H0 held primary-release tail.
// A real existing control must grant the Down and the eventual clicked
// response; this helper never consumes, fabricates, or replays raw input.
// Keep Zoom's established launcher route independent; other local callers
// share these mechanics without transferring their ownership between scopes.
#[derive(Clone)]
struct ScopedPrimaryInput {
    pre: ActivationBatch,
    post: ActivationBatch,
    raw_down: Option<egui::Pos2>,
    raw_empty: bool,
}

impl ScopedPrimaryInput {
    fn capture(ctx: &egui::Context, pre: Option<&ActivationBatch>, raw: &[egui::Event]) -> Option<Self> {
        let frame = ctx.cumulative_frame_nr();
        let pass = ctx.cumulative_pass_nr();
        let pre = pre
            .filter(|batch| batch.frame == frame && batch.pass == pass)
            .cloned()
            .or_else(|| ctx.plugin_opt::<CommandActivationPreInput>().is_none().then(|| ActivationBatch::capture(frame, pass, raw)))?;
        let post = ActivationBatch::capture(frame, pass, raw);
        let mut down = None;
        let pure_down = raw.iter().all(|event| match event {
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers }
                if modifiers.is_none() && down.is_none() =>
            {
                down = Some(*pos);
                true
            }
            egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_) => true,
            egui::Event::ModifiersChanged(modifiers) => modifiers.is_none(),
            _ => false,
        });
        Some(Self { pre, post, raw_down: pure_down.then_some(down).flatten(), raw_empty: raw.is_empty() })
    }

    fn current(&self, ctx: &egui::Context) -> bool {
        self.pre.frame == ctx.cumulative_frame_nr() && self.pre.pass == ctx.cumulative_pass_nr() && !self.pre.overflow && !self.post.overflow
    }
}

#[derive(Clone, Copy)]
struct ScopedPrimaryRelease {
    frame: u64,
    pass: u64,
    leaf: egui::Id,
    rect: egui::Rect,
    interact_rect: egui::Rect,
    layer: egui::LayerId,
    up: egui::Pos2,
}

impl ScopedPrimaryRelease {
    fn id(owner: egui::Id) -> egui::Id {
        owner.with("scoped-primary-release")
    }

    fn begin(ctx: &egui::Context, owner: egui::Id) {
        let frame = ctx.cumulative_frame_nr();
        let id = Self::id(owner);
        ctx.data_mut(|data| {
            if data.get_temp::<Self>(id).is_some_and(|r| r.frame.checked_add(1).is_none_or(|end| end < frame)) {
                data.remove::<Self>(id);
            }
        });
    }

    fn retire(ctx: &egui::Context, owner: egui::Id) {
        ctx.data_mut(|data| data.remove::<Self>(Self::id(owner)));
    }

    fn actual_leaf(response: &egui::Response) -> bool {
        response.enabled()
            && response.interact_rect.is_positive()
            && !pho_ui::runtime::measure::active(&response.ctx)
            && response.ctx.widget_rect_last_pass(response.id).is_some_and(|prior| {
                prior.enabled
                    && prior.visible
                    && prior.sense.interactive()
                    && prior.rect == response.rect
                    && prior.interact_rect == response.interact_rect
                    && prior.layer_id == response.layer_id
            })
    }

    fn same_leaf(self, response: &egui::Response) -> bool {
        self.leaf == response.id && self.rect == response.rect && self.interact_rect == response.interact_rect && self.layer == response.layer_id
    }

    fn observe(ctx: &egui::Context, owner: egui::Id, response: &egui::Response, eligible: bool, visible: bool, input: Option<&ScopedPrimaryInput>) {
        let Some(input) = input.filter(|input| input.current(ctx)) else { return };
        if response.ctx != *ctx
            || !eligible
            || !visible
            || !Self::actual_leaf(response)
            || !response.is_pointer_button_down_on()
            || response.clicked_by(egui::PointerButton::Primary)
            || !ctx.input(|i| i.focused && !i.viewport().close_requested() && i.pointer.button_down(egui::PointerButton::Primary))
        {
            return;
        }
        let id = Self::id(owner);
        if let Some([down, up]) = input.pre.zoom_primary_pair
            && input.raw_down == Some(down)
            && response.interact_rect.contains(down)
            && response.interact_rect.contains(up)
        {
            let receipt = Self {
                frame: input.pre.frame,
                pass: input.pre.pass,
                leaf: response.id,
                rect: response.rect,
                interact_rect: response.interact_rect,
                layer: response.layer_id,
                up,
            };
            ctx.data_mut(|data| data.insert_temp(id, receipt));
        } else if input.pre.edges.is_empty()
            && input.raw_empty
            && let Some(mut receipt) = ctx.data(|data| data.get_temp::<Self>(id))
            && receipt.frame == input.pre.frame
            && receipt.pass.checked_add(1) == Some(input.pre.pass)
            && receipt.same_leaf(response)
        {
            // A discarded pass can only reconfirm the same already-held
            // leaf. A later pass without it cannot supply new authority.
            receipt.pass = input.pre.pass;
            ctx.data_mut(|data| data.insert_temp(id, receipt));
        }
    }

    fn allows(ctx: &egui::Context, owner: egui::Id, response: &egui::Response, input: &ScopedPrimaryInput) -> bool {
        if response.ctx != *ctx || !response.clicked_by(egui::PointerButton::Primary) {
            return false;
        }
        let id = Self::id(owner);
        let frame = ctx.cumulative_frame_nr();
        let receipt = ctx.data_mut(|data| {
            let old = data.get_temp::<Self>(id);
            if old.is_some_and(|old| old.frame < frame) {
                data.remove::<Self>(id);
            }
            old
        });
        if !input.current(ctx)
            || !Self::actual_leaf(response)
            || !ctx.input(|i| i.focused && !i.viewport().close_requested() && !i.pointer.any_down())
        {
            return false;
        }
        let exact_up = input.pre.zoom_primary_up.is_some_and(|up| input.post.zoom_primary_up == Some(up) && response.interact_rect.contains(up));
        let exact_pair = input.pre.zoom_primary_pair.is_some_and(|[down, up]| {
            input.post.zoom_primary_pair == Some([down, up]) && response.interact_rect.contains(down) && response.interact_rect.contains(up)
        });
        exact_up
            || exact_pair
            || input.pre.edges.is_empty()
                && receipt.is_some_and(|receipt| {
                    receipt.frame.checked_add(1) == Some(input.pre.frame)
                        && receipt.pass.checked_add(1) == Some(input.pre.pass)
                        && receipt.same_leaf(response)
                        && input.post.zoom_primary_up == Some(receipt.up)
                })
    }
}
