// Input ownership for the existing all-fit Home Font group only. No layout
// change and no claim for other wide groups. The proven Paragraph mechanics
// are mirrored here with a distinct per-document route and typed actual picker
// receipts, leaving Paragraph and status behavior unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FontPickerKind {
    Family,
    Color,
    Highlight,
}

impl FontPickerKind {
    fn from_action(action: ToolbarAction) -> Option<Self> {
        match action {
            ToolbarAction::FontName(_) => Some(Self::Family),
            ToolbarAction::FontColor(..) => Some(Self::Color),
            ToolbarAction::Highlight(..) => Some(Self::Highlight),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FontPickerIdentity {
    kind: FontPickerKind,
    combo: egui::Id,
}

#[derive(Clone)]
struct FontPickerReceipt {
    identity: FontPickerIdentity,
    popup_scope: Option<egui::Id>,
    popup_leaves: Vec<egui::Id>,
    popup_rect: Option<egui::Rect>,
    choice: Option<ToolbarAction>,
    #[cfg(test)]
    composite_icon_rect: Option<egui::Rect>,
}

#[derive(Clone)]
struct WideFontSurface {
    rect: egui::Rect,
    scope: egui::Id,
    dense_scope: Option<egui::Id>,
    caption: Option<egui::Id>,
    leaves: Vec<egui::Id>,
    bounds: Vec<(egui::Id, egui::Rect)>,
    pickers: Vec<FontPickerReceipt>,
    activated_leaf: Option<ParagraphLeafReceipt>,
    focus: Option<egui::Id>,
}

impl WideFontSurface {
    fn contains_focus(&self, ctx: &egui::Context, id: egui::Id) -> bool {
        self.leaves.contains(&id)
            || self.caption == Some(id)
            || status_scope_contains(ctx, self.scope, id)
            || self.pickers.iter().any(|picker| picker.popup_scope.is_some_and(|scope| status_scope_contains(ctx, scope, id)))
    }
    fn any_open(&self, ctx: &egui::Context) -> bool {
        self.pickers.iter().any(|picker| egui::ComboBox::is_open(ctx, picker.identity.combo))
    }
    fn unique_open(&self, ctx: &egui::Context) -> Option<FontPickerIdentity> {
        let mut open = self.pickers.iter().filter(|picker| egui::ComboBox::is_open(ctx, picker.identity.combo));
        let first = open.next()?;
        open.next().is_none().then_some(first.identity)
    }
    fn picker(&self, id: FontPickerIdentity) -> Option<&FontPickerReceipt> {
        self.pickers.iter().find(|picker| picker.identity == id)
    }
    fn close(&self, ctx: &egui::Context) {
        for picker in &self.pickers {
            egui::Popup::close_id(ctx, picker.identity.combo.with("popup"));
        }
    }
    fn surrender_focus(&self, ctx: &egui::Context) {
        if let Some(focus) = ctx.memory(|m| m.focused()).filter(|id| self.contains_focus(ctx, *id)) {
            ctx.memory_mut(|m| m.surrender_focus(focus));
        }
    }
}

#[derive(Clone, Copy)]
struct FontPriorFocus {
    id: egui::Id,
    rect: egui::Rect,
    layer: egui::LayerId,
    canvas: bool,
}

#[derive(Clone, Default)]
struct WideFontRoute {
    surface: Option<WideFontSurface>,
    buttons: [bool; egui::NUM_POINTER_BUTTONS],
    keys: Vec<egui::Key>,
    fenced_frame: Option<u64>,
    fence_buttons: [bool; egui::NUM_POINTER_BUTTONS],
    fence_keys: Vec<egui::Key>,
    abandoned_buttons: [bool; egui::NUM_POINTER_BUTTONS],
    abandoned_keys: Vec<egui::Key>,
    // Craft strips certain focused activation presses/releases before egui.
    // These UI-only receipts are not raw-input tombstones.
    craft_seen: Vec<egui::Key>,
    craft_activation: Vec<egui::Key>,
    craft_fence: Vec<egui::Key>,
    popup_open_frame: Option<(FontPickerIdentity, u64)>,
    find_open: bool,
    modal_from_font: bool,
    prior_focus: Option<FontPriorFocus>,
    pending_other_focus: Option<(FontPriorFocus, u64, egui::Rect)>,
}

fn wide_font_input_id(document: &DocumentWindow) -> egui::Id {
    egui::Id::unique(("pho-docs-wide-font-input", &document.session_id))
}

struct WideFontInputFrame {
    id: egui::Id,
    route: WideFontRoute,
    events: Vec<egui::Event>,
    craft_held: Vec<egui::Key>,
    entry_focus: Option<egui::Id>,
    fence_processed: bool,
    fence_transition: bool,
    popup_was_open: bool,
    open_before: Option<FontPickerIdentity>,
    popup_dismissal: bool,
    keyboard_before: bool,
    popup_shortcuts_before: bool,
    key_tips_before: bool,
    escape_from_modal: bool,
    surface: Option<WideFontSurface>,
    retiring: bool,
    popup_opened: bool,
    accepted_launcher: bool,
    pending_craft_activation: Option<(egui::Key, ToolbarAction)>,
    stale_focus_rejected: bool,
    restore_canvas_focus: bool,
}

struct WideFontOwnership {
    events: Vec<bool>,
    keyboard: bool,
    primary_owned: bool,
    popup_shortcuts: bool,
    restore_canvas_focus: bool,
}

impl WideFontInputFrame {
    fn begin(document: &DocumentWindow, ui: &Ui, events: &[egui::Event]) -> Self {
        let ctx = ui.ctx();
        let id = wide_font_input_id(document);
        let mut route = ctx.data(|d| d.get_temp::<WideFontRoute>(id)).unwrap_or_default();
        // For an unrelated prior control we can validate actual registration
        // only after the transition pass has finished. Do not request an old
        // guessed ID, or compete with actual fresh input/focus/a modal.
        if let Some((prior, frame, screen)) = route.pending_other_focus.take() {
            if frame == ctx.cumulative_frame_nr() {
                route.pending_other_focus = Some((prior, frame, screen));
            } else if !canvas_input_blocked(document)
                && ctx.memory(|m| m.focused()).is_none()
                && !events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::PointerButton { pressed: true, .. }
                            | egui::Event::AccessKitActionRequest(_)
                            | egui::Event::Key { pressed: true, .. }
                    )
                })
                && screen == ui.clip_rect()
                && ctx
                    .widget_rect_last_pass(prior.id)
                    .is_some_and(|r| r.enabled && r.sense.interactive() && r.rect == prior.rect && r.layer_id == prior.layer)
            {
                ctx.memory_mut(|m| m.request_focus(prior.id));
            }
        }
        let old = route.surface.as_ref();
        let popup_was_open = old.is_some_and(|s| s.any_open(ctx));
        let open_before = old.and_then(|s| s.unique_open(ctx));
        let entry_focus = ctx.memory(|m| m.focused()).filter(|id| old.is_some_and(|s| s.contains_focus(ctx, *id)));
        let prior_focus = entry_focus.is_some() || old.is_some_and(|s| s.focus.is_some_and(|id| ctx.memory(|m| m.had_focus_last_frame(id))));
        let new_find = document.find_open && !route.find_open;
        let focused_find = document.find_open && document.find_text_focused;
        let superseded = canvas_input_blocked(document)
            || new_find
            || document.text_fallback
            || document.backstage.is_some()
            || document.active_tab != RibbonTab::Home
            || document.ribbon_collapsed
            || document.read_only_view
            || document.focus_mode
            || document.outline_view
            || document.draft_view;
        let escape = events.iter().any(|event| matches!(event, egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }));
        let outside = old.and_then(|s| open_before.and_then(|id| s.picker(id))).is_some_and(|picker| {
            events.iter().any(
                |event| matches!(event, egui::Event::PointerButton {pos, pressed:true, ..} if picker.popup_rect.is_none_or(|r| !r.contains(*pos))),
            )
        });
        let popup_dismissal = popup_was_open
            && (open_before.is_none() || superseded || focused_find || escape || outside || key_tip_transition_pending(document.key_tips, events));
        if let Some(s) = old {
            if popup_dismissal || superseded {
                s.close(ctx);
            }
            if superseded {
                s.surrender_focus(ctx);
            } else if popup_dismissal
                && escape
                && prior_focus
                && !outside
                && let Some(id) = open_before
            {
                ctx.memory_mut(|m| m.request_focus(id.combo));
            }
        }
        if popup_dismissal || (superseded && old.is_some()) {
            route.fenced_frame = Some(ctx.cumulative_frame_nr());
        }
        route.find_open = document.find_open;
        route.modal_from_font &= document.font_dialog;
        let keyboard_before = !superseded && !focused_find && (prior_focus || popup_was_open);
        Self {
            id,
            route,
            events: events.to_vec(),
            craft_held: pho_ui::runtime::keys::held(ctx).into_iter().map(|key| key.to_egui()).collect(),
            entry_focus,
            fence_processed: false,
            fence_transition: false,
            popup_was_open,
            open_before,
            popup_dismissal,
            keyboard_before,
            popup_shortcuts_before: popup_was_open && !superseded,
            key_tips_before: document.key_tips,
            escape_from_modal: false,
            surface: None,
            retiring: superseded,
            popup_opened: false,
            accepted_launcher: false,
            pending_craft_activation: None,
            stale_focus_rejected: false,
            restore_canvas_focus: false,
        }
    }

    fn note_modal_escape(&mut self) {
        // Only a real Font dialog opened by the actual accepted launcher may
        // inherit this matching Escape release. A different modal keeps its route.
        self.escape_from_modal = std::mem::take(&mut self.route.modal_from_font);
    }

    fn note_actual_launcher(ctx: &egui::Context, id: egui::Id) {
        if let Some(mut route) = ctx.data(|d| d.get_temp::<WideFontRoute>(id)) {
            route.modal_from_font = true;
            ctx.data_mut(|d| d.insert_temp(id, route));
        }
    }

    fn surrender_entry_focus(&self, ctx: &egui::Context) {
        if let Some(id) = self.entry_focus {
            // Don't re-interpret an old auto-ID scope after a different tab
            // rendered; only the actual captured entry focus may be retired.
            if ctx.memory(|m| m.has_focus(id)) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
    }

    fn update_action_fence(&mut self, ctx: &egui::Context, current: Option<egui::Rect>, changed: bool) {
        const BUTTONS: [egui::PointerButton; egui::NUM_POINTER_BUTTONS] = [
            egui::PointerButton::Primary,
            egui::PointerButton::Secondary,
            egui::PointerButton::Middle,
            egui::PointerButton::Extra1,
            egui::PointerButton::Extra2,
        ];
        self.fence_processed = true;
        self.fence_transition |= changed;
        let old = self.route.surface.as_ref().map(|s| s.rect);
        let in_group = |p| current.is_some_and(|r| r.contains(p)) || old.is_some_and(|r| r.contains(p));
        let mut blocked = changed;
        if changed {
            for key in &self.route.craft_activation {
                if !self.route.craft_fence.contains(key) {
                    self.route.craft_fence.push(*key);
                }
            }
            for ((held, owned), abandoned) in self.route.fence_buttons.iter_mut().zip(self.route.buttons).zip(self.route.abandoned_buttons) {
                *held |= owned && !abandoned;
            }
            for key in &self.route.keys {
                if !self.route.abandoned_keys.contains(key) && !self.route.fence_keys.contains(key) {
                    self.route.fence_keys.push(*key);
                }
            }
        }
        let mut transition_press = false;
        for event in &self.events {
            match event {
                egui::Event::PointerButton { pos, button, pressed, .. } => {
                    let held = &mut self.route.fence_buttons[*button as usize];
                    self.route.abandoned_buttons[*button as usize] = false;
                    if *pressed {
                        if changed {
                            *held = in_group(*pos) || self.popup_was_open;
                            transition_press |= *held;
                        } else {
                            // Fresh presses supersede abandoned UI holds; the
                            // raw-input tombstones are separately retained.
                            *held = false;
                        }
                    } else if std::mem::take(held) {
                        blocked = true;
                    }
                }
                egui::Event::Key { key, pressed, repeat, .. } => {
                    let held = self.route.fence_keys.contains(key);
                    if !*pressed || !*repeat {
                        self.route.abandoned_keys.retain(|old| old != key);
                    }
                    if *pressed {
                        if changed && (self.keyboard_before || self.popup_was_open || transition_press) {
                            if !held {
                                self.route.fence_keys.push(*key);
                            }
                        } else if !*repeat {
                            self.route.fence_keys.retain(|old| old != key);
                        }
                    } else if held {
                        self.route.fence_keys.retain(|old| old != key);
                        blocked = true;
                    }
                }
                egui::Event::WindowFocused(false) => {
                    blocked |= self.route.fence_buttons.iter().any(|held| *held) || !self.route.fence_keys.is_empty();
                    // Remember that this physical ownership generation was
                    // abandoned. A later reentry must not re-seed the UI fence
                    // from the long-lived raw tombstone if egui still holds a button.
                    for ((abandoned, owned), fenced) in self.route.abandoned_buttons.iter_mut().zip(self.route.buttons).zip(self.route.fence_buttons)
                    {
                        *abandoned |= owned || fenced;
                    }
                    for key in self.route.keys.iter().chain(&self.route.fence_keys) {
                        if !self.route.abandoned_keys.contains(key) {
                            self.route.abandoned_keys.push(*key);
                        }
                    }
                    self.route.fence_buttons.fill(false);
                    self.route.fence_keys.clear();
                }
                _ => {}
            }
        }
        // Reconcile physical state only for the UI fence; raw tombstones remain
        // until matching up or a new press even if egui loses focus/PointerGone.
        ctx.input(|input| {
            for ((held, abandoned), button) in self.route.fence_buttons.iter_mut().zip(&mut self.route.abandoned_buttons).zip(BUTTONS) {
                if *held && (!input.focused || !input.pointer.button_down(button)) {
                    *held = false;
                    *abandoned = true;
                    blocked = true;
                }
            }
            let before = self.route.fence_keys.len();
            let abandoned = &mut self.route.abandoned_keys;
            self.route.fence_keys.retain(|key| {
                let active = input.focused && input.key_down(*key);
                if !active && !abandoned.contains(key) {
                    abandoned.push(*key);
                }
                active
            });
            blocked |= self.route.fence_keys.len() != before;
        });
        // Unlike egui key_down, Craft's public held set includes its withheld
        // activation presses. Fence only the previously accepted UI-origin
        // receipt through an actual route change and its disappearance frame.
        let craft_before = self.route.craft_fence.len();
        let focused = ctx.input(|i| i.focused);
        self.route.craft_fence.retain(|key| focused && self.craft_held.contains(key));
        blocked |= self.route.craft_fence.len() != craft_before;
        let held = self.route.fence_buttons.iter().any(|held| *held) || !self.route.fence_keys.is_empty() || !self.route.craft_fence.is_empty();
        if blocked || held {
            self.route.fenced_frame = Some(ctx.cumulative_frame_nr());
            if !held {
                ctx.request_repaint();
            }
        }
    }

    fn record_craft_activation(&mut self, ctx: &egui::Context, surface: &WideFontSurface, action: ToolbarAction) {
        // An accepted existing leaf is the proof of activation, not merely a
        // key found held while focus happens to move. Exclude a previously
        // held canvas key, raw presses, pointer and AT clicks.
        let Some(leaf) = surface.activated_leaf.filter(|leaf| {
            leaf.accepted == Some(action) && leaf.focused_nonpointer && self.entry_focus == Some(leaf.id) && ctx.memory(|m| m.has_focus(leaf.id))
        }) else {
            return;
        };
        if self.events.iter().any(|event| match event {
            egui::Event::PointerButton { .. } => true,
            egui::Event::AccessKitActionRequest(req) => req.action == egui::accesskit::Action::Click && req.target_node == leaf.id.accesskit_id(),
            _ => false,
        }) {
            return;
        }
        let mut newly = self.craft_held.iter().copied().filter(|key| {
            matches!(key, egui::Key::Enter | egui::Key::Space)
                && !self.route.craft_seen.contains(key)
                && !self.events.iter().any(|event| matches!(event, egui::Event::Key {key: raw, pressed: true, ..} if raw == key))
        });
        let first = newly.next();
        if let Some(key) = first.filter(|_| newly.next().is_none())
            && !self.route.craft_activation.contains(&key)
        {
            self.pending_craft_activation = Some((key, action));
        }
    }

    fn reject_fenced_focus(&mut self, ctx: &egui::Context, surface: &WideFontSurface) {
        let Some(focus) = ctx.memory(|m| m.focused()).filter(|id| {
            surface.leaves.contains(id) || surface.caption == Some(*id) || surface.pickers.iter().any(|picker| picker.popup_leaves.contains(id))
        }) else {
            return;
        };
        // Only this actually registered current leaf (including launcher and
        // ComboBox), and only a matching delivered stale Focus request. A
        // stable genuine focus on another control or a pointer is never cleared.
        if !self.events.iter().any(|event| {
            matches!(event, egui::Event::AccessKitActionRequest(req)
            if req.action == egui::accesskit::Action::Focus && req.target_node == focus.accesskit_id())
        }) {
            return;
        }
        ctx.memory_mut(|m| m.surrender_focus(focus));
        self.stale_focus_rejected = true;
        let competing = self.events.iter().any(|event| match event {
            egui::Event::PointerButton { pressed: true, .. } | egui::Event::Key { pressed: true, .. } => true,
            egui::Event::AccessKitActionRequest(req) => req.action != egui::accesskit::Action::Focus || req.target_node != focus.accesskit_id(),
            _ => false,
        });
        if !competing
            && !self.retiring
            && !self.popup_was_open
            && let Some(prior) = self.route.prior_focus.filter(|prior| prior.id != focus && ctx.memory(|m| m.had_focus_last_frame(prior.id)))
        {
            if prior.canvas {
                // The current real canvas (not a historical ID) will restore
                // its own focus after its existing response is registered.
                self.restore_canvas_focus = true;
            } else {
                // Confirm the prior unrelated widget was actually registered
                // on the completed transition frame before attempting restore.
                self.route.pending_other_focus = Some((prior, ctx.cumulative_frame_nr(), ctx.content_rect()));
                ctx.request_repaint();
            }
        }
    }

    fn retire_dense_focus(&mut self, ctx: &egui::Context, surface: &WideFontSurface) {
        // A dense scope belongs to one actual layout epoch. Only identities
        // that will never be reused can be removed from egui's prior-focus
        // cache. Legacy layout IDs still use the existing transition fence.
        if surface.dense_scope.is_none() {
            return;
        }
        self.reject_fenced_focus(ctx, surface);
        ctx.memory_mut(|m| {
            for id in &surface.leaves {
                m.ignore_focus(*id);
            }
            for picker in &surface.pickers {
                for id in &picker.popup_leaves {
                    m.ignore_focus(*id);
                }
            }
            if let Some(caption) = surface.caption {
                m.ignore_focus(caption);
            }
        });
    }

    fn note_actual_focus(ctx: &egui::Context, id: egui::Id, canvas: Option<egui::Id>, blocked: bool) {
        if let Some(mut route) = ctx.data(|d| d.get_temp::<WideFontRoute>(id)) {
            // Record the genuine focus *after* the central canvas gets its
            // response and any existing pointer request for focus.
            route.prior_focus = if blocked {
                route.pending_other_focus = None;
                None
            } else {
                ctx.memory(|m| m.focused())
                    .filter(|focus| !route.surface.as_ref().is_some_and(|s| s.leaves.contains(focus) || s.contains_focus(ctx, *focus)))
                    .and_then(|focus| {
                        ctx.read_response(focus).filter(|r| r.enabled() && r.rect.is_positive()).map(|r| FontPriorFocus {
                            id: focus,
                            rect: r.rect,
                            layer: r.layer_id,
                            canvas: canvas == Some(focus),
                        })
                    })
            };
            ctx.data_mut(|d| d.insert_temp(id, route));
        }
    }

    fn observe(&mut self, ctx: &egui::Context, mut surface: WideFontSurface, changed: bool, retiring: bool, action: Option<ToolbarAction>) -> bool {
        let moved = self.route.surface.as_ref().is_some_and(|old| {
            old.scope != surface.scope
                || old.rect != surface.rect
                || old.bounds != surface.bounds
                || old.pickers.iter().map(|p| p.identity).ne(surface.pickers.iter().map(|p| p.identity))
        });
        let retiring = retiring || self.retiring;
        self.retiring = retiring;
        let complete =
            surface.rect.is_positive() && surface.leaves.len() == 16 && surface.bounds.len() == surface.leaves.len() && surface.pickers.len() == 3;
        let transition = changed || moved || retiring || self.popup_dismissal || !complete;
        self.update_action_fence(ctx, Some(surface.rect), transition);
        let retired = self.route.surface.as_ref().filter(|old| old.dense_scope.is_some() && old.dense_scope != surface.dense_scope).cloned();
        if let Some(old) = retired.as_ref() {
            self.retire_dense_focus(ctx, old);
        }
        let old = self.route.surface.as_ref();
        // Keep only real previously observed popup leaf IDs for the same
        // legacy control during this route. Never register a synthetic ID.
        if let Some(old) = old {
            for picker in &mut surface.pickers {
                if let Some(prior) = old.picker(picker.identity) {
                    for id in &prior.popup_leaves {
                        if !picker.popup_leaves.contains(id) {
                            picker.popup_leaves.push(*id);
                        }
                    }
                }
            }
        }
        let open_after = surface.unique_open(ctx);
        let ambiguous = surface.any_open(ctx) && open_after.is_none();
        self.popup_opened |= surface.any_open(ctx);
        if let Some(id) = open_after.filter(|id| Some(*id) != self.open_before) {
            self.route.popup_open_frame = Some((id, ctx.cumulative_frame_nr()));
        }
        if ambiguous {
            self.route.fenced_frame = Some(ctx.cumulative_frame_nr());
        }
        if transition || ambiguous {
            if let Some(old) = old {
                old.close(ctx);
            }
            if moved || retiring {
                self.surrender_entry_focus(ctx);
            }
            surface.close(ctx);
        }
        let fenced = self.route.fenced_frame == Some(ctx.cumulative_frame_nr());
        if fenced || ambiguous {
            surface.close(ctx);
            self.reject_fenced_focus(ctx, &surface);
        }
        let choice_kind = action.and_then(FontPickerKind::from_action);
        let prior_picker = self
            .open_before
            .filter(|id| Some(id.kind) == choice_kind)
            .filter(|id| self.route.popup_open_frame.is_some_and(|(opened, frame)| opened == *id && frame != ctx.cumulative_frame_nr()))
            .and_then(|id| surface.picker(id))
            .filter(|picker| picker.choice == action)
            .filter(|picker| open_after.is_none_or(|id| id == picker.identity));
        let is_choice = choice_kind.is_some();
        let accept =
            !fenced && !retiring && !ambiguous && (!is_choice || prior_picker.is_some()) && (!self.popup_was_open || is_choice || action.is_none());
        if !accept && is_choice {
            // No matching prior real popup (for example reopen+old option,
            // or a different picker superseded the old offered choice).
            self.route.fenced_frame = Some(ctx.cumulative_frame_nr());
            surface.close(ctx);
        }
        if accept && let Some(accepted) = action {
            self.record_craft_activation(ctx, &surface, accepted);
            self.route.fenced_frame = Some(ctx.cumulative_frame_nr());
            if let Some(picker) = prior_picker {
                let focus_in_popup =
                    picker.popup_scope.is_some_and(|scope| ctx.memory(|m| m.focused()).is_some_and(|id| status_scope_contains(ctx, scope, id)));
                egui::Popup::close_id(ctx, picker.identity.combo.with("popup"));
                if focus_in_popup {
                    ctx.memory_mut(|m| m.request_focus(picker.identity.combo));
                }
            }
            self.accepted_launcher = action == Some(ToolbarAction::OpenFontDialog);
        }
        self.surface = Some(surface);
        accept
    }

    fn finish(mut self, ctx: &egui::Context, events: &[egui::Event]) -> WideFontOwnership {
        let mut current = self.surface.take();
        let retiring_surface = (self.retiring || current.is_none()) && self.route.surface.is_some();
        if !self.fence_processed || (retiring_surface && !self.fence_transition) {
            self.update_action_fence(ctx, current.as_ref().map(|s| s.rect), retiring_surface);
        }
        if self.retiring || current.is_none() {
            if let Some(s) = self.route.surface.clone() {
                self.reject_fenced_focus(ctx, &s);
                self.retire_dense_focus(ctx, &s);
                s.close(ctx);
                self.surrender_entry_focus(ctx);
            }
            if let Some(s) = &current {
                self.reject_fenced_focus(ctx, s);
                self.retire_dense_focus(ctx, s);
                s.close(ctx);
            }
        }
        let old = self.route.surface.as_ref();
        let in_group = |p| current.as_ref().is_some_and(|s| s.rect.contains(p)) || old.is_some_and(|s| s.rect.contains(p));
        let popup_is_open = !self.retiring && current.as_ref().is_some_and(|s| s.any_open(ctx));
        let focus =
            if self.retiring { None } else { ctx.memory(|m| m.focused()).filter(|id| current.as_ref().is_some_and(|s| s.contains_focus(ctx, *id))) };
        // Determine ordered ownership, not the physical page under a clipped
        // Ribbon. A real canvas-origin hold keeps its release and moves even
        // when it crosses the group. Missing release retains a bounded tombstone.
        let mut keyboard =
            self.keyboard_before || self.popup_was_open || self.popup_opened || popup_is_open || focus.is_some() || self.stale_focus_rejected;
        let mut key_tips = self.key_tips_before;
        let mut popup_opened_by_press = false;
        let mut flags = Vec::with_capacity(events.len());
        for event in events {
            let owned = match event {
                egui::Event::PointerButton { pos, button, pressed, .. } => {
                    let capture = &mut self.route.buttons[*button as usize];
                    if *pressed {
                        let on_group = in_group(*pos);
                        *capture = on_group || self.popup_was_open || popup_opened_by_press;
                        popup_opened_by_press |= (self.popup_opened || popup_is_open) && on_group;
                        // A fresh non-popup press outside the group is normal
                        // existing interaction, not continuing old ribbon focus.
                        keyboard = *capture || popup_opened_by_press;
                        *capture
                    } else {
                        std::mem::take(capture)
                    }
                }
                egui::Event::Key { key, pressed, repeat, modifiers, .. } => {
                    let was_owned = self.route.keys.contains(key);
                    if *pressed {
                        if !*repeat {
                            self.route.keys.retain(|held| held != key);
                        }
                        let capture = keyboard || (*repeat && was_owned) || (self.escape_from_modal && *key == egui::Key::Escape);
                        if capture && !self.route.keys.contains(key) {
                            self.route.keys.push(*key);
                        }
                        // Leave only the existing key-tip routes to their actual
                        // dispatcher, including a same-batch Alt press + valid tab
                        // letter. Arbitrary Alt/Ctrl text is never exempted.
                        let intentional_tip = if matches!(key, egui::Key::AltLeft | egui::Key::AltRight) {
                            key_tips = !key_tips;
                            true
                        } else if key_tips
                            && ((modifiers.alt && key_tip_route(*key).is_some()) || (*key == egui::Key::Escape && !self.popup_was_open))
                        {
                            key_tips = false;
                            true
                        } else {
                            false
                        };
                        capture && !intentional_tip
                    } else {
                        self.route.keys.retain(|held| held != key);
                        was_owned
                    }
                }
                egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_) | egui::Event::Copy | egui::Event::Cut => keyboard,
                _ => false,
            };
            flags.push(owned);
        }
        let primary_owned = self.route.buttons[egui::PointerButton::Primary as usize];
        if let Some(s) = &mut current {
            s.focus = focus;
        }
        self.route.surface = if self.retiring { None } else { current };
        let focused = ctx.input(|i| i.focused);
        self.route.craft_activation.retain(|key| focused && self.craft_held.contains(key));
        self.route.craft_seen = self.craft_held;
        if !popup_is_open {
            self.route.popup_open_frame = None;
        }
        ctx.data_mut(|d| d.insert_temp(self.id, self.route));
        WideFontOwnership {
            events: flags,
            // Fallback for a consumed/replayed raw key not in the snapshot;
            // explicit ordered snapshot entries preserve real canvas gestures.
            keyboard,
            primary_owned,
            popup_shortcuts: self.popup_was_open || self.popup_opened || popup_is_open,
            restore_canvas_focus: self.restore_canvas_focus,
        }
    }

    fn retire(mut self, ctx: &egui::Context, events: &[egui::Event]) {
        self.retiring = true;
        self.route.prior_focus = None;
        self.route.pending_other_focus = None;
        let _ = self.finish(ctx, events);
    }
}
