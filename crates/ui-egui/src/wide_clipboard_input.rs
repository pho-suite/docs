// Input ownership for the existing all-fit Home Clipboard only. The actual
// buttons, order, IDs, paint, registry and clipboard transport are unchanged.
// This scope has no picker or launcher. In particular it must never claim
// Event::Paste: accepted Ribbon Paste delivery remains a separate finding.
#[derive(Clone, Copy)]
struct ClipboardLeafReceipt {
    id: egui::Id,
    accepted: Option<ToolbarAction>,
    focused_nonpointer: bool,
}

#[derive(Clone)]
struct WideClipboardSurface {
    rect: egui::Rect,
    scope: egui::Id,
    caption: Option<egui::Id>,
    leaves: Vec<egui::Id>,
    bounds: Vec<(egui::Id, egui::Rect)>,
    activated_leaf: Option<ClipboardLeafReceipt>,
    focus: Option<egui::Id>,
}

impl WideClipboardSurface {
    fn contains_focus(&self, ctx: &egui::Context, id: egui::Id) -> bool {
        self.leaves.contains(&id) || self.caption == Some(id) || status_scope_contains(ctx, self.scope, id)
    }
    fn surrender_focus(&self, ctx: &egui::Context) {
        if let Some(focus) = ctx.memory(|m| m.focused()).filter(|id| self.contains_focus(ctx, *id)) {
            ctx.memory_mut(|m| m.surrender_focus(focus));
        }
    }
}

#[derive(Clone, Copy)]
struct ClipboardPriorFocus {
    id: egui::Id,
    rect: egui::Rect,
    layer: egui::LayerId,
    canvas: bool,
}

#[derive(Clone, Default)]
struct WideClipboardRoute {
    surface: Option<WideClipboardSurface>,
    buttons: [bool; egui::NUM_POINTER_BUTTONS],
    keys: Vec<egui::Key>,
    fenced_frame: Option<u64>,
    fence_buttons: [bool; egui::NUM_POINTER_BUTTONS],
    fence_keys: Vec<egui::Key>,
    abandoned_buttons: [bool; egui::NUM_POINTER_BUTTONS],
    abandoned_keys: Vec<egui::Key>,
    // Public Craft-held activation is a separate UI receipt, never a raw key.
    craft_seen: Vec<egui::Key>,
    // Only the root accepted keyboard Paste's actual Canvas focus transfer
    // can seed these input-only matching release tombstones.
    root_paste_keys: Vec<RootPasteHeldKey>,
    craft_activation: Vec<egui::Key>,
    craft_fence: Vec<egui::Key>,
    find_open: bool,
    prior_focus: Option<ClipboardPriorFocus>,
    pending_other_focus: Option<(ClipboardPriorFocus, u64, egui::Rect)>,
}

fn wide_clipboard_input_id(document: &DocumentWindow) -> egui::Id {
    egui::Id::unique(("pho-docs-wide-clipboard-input", &document.session_id))
}

struct WideClipboardInputFrame {
    id: egui::Id,
    route: WideClipboardRoute,
    events: Vec<egui::Event>,
    craft_held: Vec<egui::Key>,
    entry_focus: Option<egui::Id>,
    fence_processed: bool,
    fence_transition: bool,
    keyboard_before: bool,
    key_tips_before: bool,
    surface: Option<WideClipboardSurface>,
    retiring: bool,
    pending_craft_activation: Option<(egui::Key, ToolbarAction)>,
    stale_focus_rejected: bool,
    restore_canvas_focus: bool,
}

struct WideClipboardOwnership {
    events: Vec<bool>,
    keyboard: bool,
    primary_owned: bool,
    restore_canvas_focus: bool,
}

impl WideClipboardInputFrame {
    fn begin(document: &DocumentWindow, ui: &Ui, events: &[egui::Event]) -> Self {
        let ctx = ui.ctx();
        let id = wide_clipboard_input_id(document);
        let mut route = ctx.data(|d| d.get_temp::<WideClipboardRoute>(id)).unwrap_or_default();
        // A previous unrelated actual widget may restore only once its
        // current registration and absence of competing input are verified.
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
        if superseded && let Some(old) = old {
            old.surrender_focus(ctx);
            route.fenced_frame = Some(ctx.cumulative_frame_nr());
        }
        route.find_open = document.find_open;
        Self {
            id,
            route,
            events: events.to_vec(),
            craft_held: pho_ui::runtime::keys::held(ctx).into_iter().map(|key| key.to_egui()).collect(),
            entry_focus,
            fence_processed: false,
            fence_transition: false,
            keyboard_before: !superseded && !focused_find && prior_focus,
            key_tips_before: document.key_tips,
            surface: None,
            retiring: superseded,
            pending_craft_activation: None,
            stale_focus_rejected: false,
            restore_canvas_focus: false,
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
                            *held = in_group(*pos);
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
                        if changed && (self.keyboard_before || transition_press) {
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

    fn record_craft_activation(&mut self, ctx: &egui::Context, surface: &WideClipboardSurface, action: ToolbarAction) {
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

    fn reject_fenced_focus(&mut self, ctx: &egui::Context, surface: &WideClipboardSurface) {
        let Some(focus) = ctx.memory(|m| m.focused()).filter(|id| surface.leaves.contains(id) || surface.caption == Some(*id)) else {
            return;
        };
        // Only this actually registered current leaf or caption, and a
        // matching delivered stale Focus request. A
        // stable genuine focus on another control or a pointer is never cleared.
        if !self.events.iter().any(|event| {
            matches!(event, egui::Event::AccessKitActionRequest(req)
            if req.action == egui::accesskit::Action::Focus && req.target_node == focus.accesskit_id())
        }) {
            return;
        }
        ctx.memory_mut(|m| m.surrender_focus(focus));
        self.stale_focus_rejected = true;
        // A same-target stale Click is fenced along with its stale Focus.
        // It is not a fresh competing current action.
        let competing = self.events.iter().any(|event| match event {
            egui::Event::PointerButton { pressed: true, .. } | egui::Event::Key { pressed: true, .. } => true,
            egui::Event::AccessKitActionRequest(req) => {
                req.target_node != focus.accesskit_id() || !matches!(req.action, egui::accesskit::Action::Focus | egui::accesskit::Action::Click)
            }
            _ => false,
        });
        if !competing
            && !self.retiring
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

    fn note_actual_focus(ctx: &egui::Context, id: egui::Id, canvas: Option<egui::Id>, blocked: bool) {
        if let Some(mut route) = ctx.data(|d| d.get_temp::<WideClipboardRoute>(id)) {
            // Record the genuine focus *after* the central canvas gets its
            // response and any existing pointer request for focus.
            route.prior_focus = if blocked {
                route.pending_other_focus = None;
                None
            } else {
                ctx.memory(|m| m.focused())
                    .filter(|focus| !route.surface.as_ref().is_some_and(|s| s.leaves.contains(focus) || s.contains_focus(ctx, *focus)))
                    .and_then(|focus| {
                        ctx.read_response(focus).filter(|r| r.enabled() && r.rect.is_positive()).map(|r| ClipboardPriorFocus {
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

    fn observe(&mut self, ctx: &egui::Context, surface: WideClipboardSurface, changed: bool, retiring: bool, action: Option<ToolbarAction>) -> bool {
        let moved =
            self.route.surface.as_ref().is_some_and(|old| old.scope != surface.scope || old.rect != surface.rect || old.bounds != surface.bounds);
        let retiring = retiring || self.retiring;
        self.retiring = retiring;
        let complete = surface.rect.is_positive()
            && surface.caption.is_some()
            && surface.leaves.len() == 4
            && surface.bounds.len() == surface.leaves.len()
            && surface.leaves.iter().enumerate().all(|(index, id)| !surface.leaves[..index].contains(id))
            && surface.bounds.iter().all(|(_, rect)| rect.is_positive() && surface.rect.contains_rect(*rect));
        let transition = changed || moved || retiring || !complete;
        self.update_action_fence(ctx, Some(surface.rect), transition);
        let fenced = self.route.fenced_frame == Some(ctx.cumulative_frame_nr());
        // The legacy ID can reappear. Reject an exact delivered stale focus
        // on the current receipt before surrendering an old entry focus.
        if fenced {
            self.reject_fenced_focus(ctx, &surface);
        }
        if moved || retiring {
            self.surrender_entry_focus(ctx);
        }
        let accept = !fenced && !retiring;
        if accept && let Some(accepted) = action {
            self.record_craft_activation(ctx, &surface, accepted);
            // One accepted action in this actual cumulative frame, even if
            // the UI discards and runs the pass again.
            self.route.fenced_frame = Some(ctx.cumulative_frame_nr());
        }
        self.surface = Some(surface);
        accept
    }

    fn finish(mut self, ctx: &egui::Context, events: &[egui::Event]) -> WideClipboardOwnership {
        let mut current = self.surface.take();
        let retiring_surface = (self.retiring || current.is_none()) && self.route.surface.is_some();
        if !self.fence_processed || (retiring_surface && !self.fence_transition) {
            self.update_action_fence(ctx, current.as_ref().map(|s| s.rect), retiring_surface);
        }
        if self.retiring || current.is_none() {
            if let Some(s) = self.route.surface.clone() {
                self.reject_fenced_focus(ctx, &s);
                self.surrender_entry_focus(ctx);
            }
            if let Some(s) = &current {
                self.reject_fenced_focus(ctx, s);
            }
        }
        let old = self.route.surface.as_ref();
        let in_group = |p| current.as_ref().is_some_and(|s| s.rect.contains(p)) || old.is_some_and(|s| s.rect.contains(p));
        let actual_focus = ctx.memory(|m| m.focused());
        let focus = if self.retiring { None } else { actual_focus.filter(|id| current.as_ref().is_some_and(|s| s.contains_focus(ctx, *id))) };
        // Each raw gesture belongs to the actual surface where it began.
        // Retain matching releases even if the visible route disappears.
        // Egui may already grant a delivered AT Focus before show_document.
        // For the proven stable Canvas -> Clipboard transition, don't let
        // that final focus steal preceding, actually delivered Canvas text
        // or key input. The matching Focus event below changes ownership at
        // its real position. Ambiguous or retired routes remain fail-closed.
        let ordered_canvas_prefix = !self.retiring
            && !self.fence_transition
            && !self.stale_focus_rejected
            && self.route.fenced_frame != Some(ctx.cumulative_frame_nr())
            && self.route.prior_focus.is_some_and(|prior| prior.canvas && ctx.memory(|m| m.had_focus_last_frame(prior.id)))
            && !old.is_some_and(|s| s.focus.is_some_and(|id| ctx.memory(|m| m.had_focus_last_frame(id))))
            && !events.iter().any(|event| matches!(event, egui::Event::PointerButton { pressed: true, .. }))
            && focus.is_some_and(|id| {
                if !current.as_ref().is_some_and(|s| s.leaves.contains(&id) || s.caption == Some(id)) {
                    return false;
                }
                let mut requests = events.iter().filter_map(|event| match event {
                    egui::Event::AccessKitActionRequest(req) => Some(req),
                    _ => None,
                });
                requests.next().is_some_and(|req| req.action == egui::accesskit::Action::Focus && req.target_node == id.accesskit_id())
                    && requests.next().is_none()
            });
        let mut keyboard = !ordered_canvas_prefix && (self.keyboard_before || focus.is_some() || self.stale_focus_rejected);
        let mut key_tips = self.key_tips_before;
        let mut flags = Vec::with_capacity(events.len());
        let mut root_paste_held = RootPasteHeldPass::default();
        for (index, event) in events.iter().enumerate() {
            let root_owned = root_paste_held.owns(&mut self.route.root_paste_keys, ctx, &self.craft_held, event, &events[index + 1..]);
            let owned = match event {
                egui::Event::PointerButton { pos, button, pressed, .. } => {
                    let capture = &mut self.route.buttons[*button as usize];
                    if *pressed {
                        *capture = in_group(*pos);
                        keyboard = *capture;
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
                        let capture = keyboard || (*repeat && was_owned);
                        if capture && !self.route.keys.contains(key) {
                            self.route.keys.push(*key);
                        }
                        // Existing shortcut processing runs before this raw
                        // loop. Leave only actual existing key-tip routes;
                        // arbitrary Alt/Ctrl text is never exempted.
                        let intentional_tip = if matches!(key, egui::Key::AltLeft | egui::Key::AltRight) {
                            key_tips = !key_tips;
                            true
                        } else if key_tips && ((modifiers.alt && key_tip_route(*key).is_some()) || *key == egui::Key::Escape) {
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
                egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Copy | egui::Event::Cut => keyboard,
                // Never swallow a paste on behalf of this group. Existing
                // separate Status/Paragraph/Font flags stay authoritative.
                egui::Event::Paste(_) => false,
                egui::Event::AccessKitActionRequest(req) if req.action == egui::accesskit::Action::Focus => {
                    if actual_focus.is_some_and(|id| id.accesskit_id() == req.target_node) && !self.stale_focus_rejected {
                        // An actual current focus request to another surface
                        // ends old local keyboard ownership for following input.
                        keyboard = focus.is_some();
                    }
                    false
                }
                _ => false,
            };
            flags.push(owned || root_owned);
        }
        RootPasteHeldPass::finish(&mut self.route.root_paste_keys, ctx, &self.craft_held);
        let primary_owned = self.route.buttons[egui::PointerButton::Primary as usize];
        if let Some(s) = &mut current {
            s.focus = focus;
        }
        self.route.surface = if self.retiring { None } else { current };
        let focused = ctx.input(|i| i.focused);
        self.route.craft_activation.retain(|key| focused && self.craft_held.contains(key));
        self.route.craft_seen = self.craft_held;
        ctx.data_mut(|d| d.insert_temp(self.id, self.route));
        WideClipboardOwnership { events: flags, keyboard, primary_owned, restore_canvas_focus: self.restore_canvas_focus }
    }

    fn retire(mut self, ctx: &egui::Context, events: &[egui::Event]) {
        self.retiring = true;
        self.route.prior_focus = None;
        self.route.pending_other_focus = None;
        let _ = self.finish(ctx, events);
    }
}
