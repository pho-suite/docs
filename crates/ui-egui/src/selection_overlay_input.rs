// Selection chrome is a separate owner. Only a real prior rendered surface can
// classify a fresh edge; matching releases survive retirement. No raw replay.
#[derive(Clone)]
struct SelectionOverlaySurface {
    rect: egui::Rect,
    scope: egui::Id,
    leaves: Vec<egui::Id>,
    popup: Option<egui::Id>,
    focus: Option<egui::Id>,
    frame: u64,
    pass: u64,
}

impl SelectionOverlaySurface {
    fn owns_focus(&self, ctx: &egui::Context, focus: egui::Id) -> bool {
        self.leaves.contains(&focus) || status_scope_contains(ctx, self.scope, focus)
    }

    fn fresh(&self, ctx: &egui::Context) -> bool {
        self.frame.checked_add(1) == Some(ctx.cumulative_frame_nr()) && self.pass.checked_add(1) == Some(ctx.cumulative_pass_nr())
    }
}

#[derive(Clone, Copy)]
struct SelectionOverlaySpace {
    frame: u64,
    time: f64,
}

impl SelectionOverlaySpace {
    fn fresh(self, frame: u64, time: f64) -> bool {
        // One physical, accepted activation companion only. Permit idle
        // redraws, never an unbounded future text event.
        frame >= self.frame && frame - self.frame <= 8 && time >= self.time && time - self.time <= 0.25
    }

    fn map_literal(batch: &ActivationBatch, events: &[egui::Event], owned: &mut [bool]) -> bool {
        if batch.overflow {
            return false;
        }
        let mut keep = true;
        let mut allowed = Vec::new();
        for edge in &batch.edges {
            if matches!(edge, ActivationEdge::LiteralSpace) {
                allowed.push(keep);
            }
            // One actual pre-Craft literal receipt spends the grant even
            // when Craft withdraws it. Every other meaningful edge is a
            // boundary; only empty/idle passes retain the companion.
            keep = false;
        }
        let total = events.iter().filter(|event| matches!(event, egui::Event::Text(text) if text == " ")).count();
        let mut ordinal = 0;
        for (event, owner) in events.iter().zip(owned) {
            if matches!(event, egui::Event::Text(text) if text == " ") {
                *owner |= CommandActivationInput::mapped(&allowed, ordinal, total);
                ordinal += 1;
            }
        }
        keep
    }
}

#[derive(Clone, Default)]
struct SelectionOverlayRoute {
    live: Option<SelectionOverlaySurface>,
    buttons: [bool; egui::NUM_POINTER_BUTTONS],
    keys: Vec<egui::Key>,
    entry_frame: Option<u64>,
    entry_live: Option<SelectionOverlaySurface>,
    frame_dismiss: bool,
    frame_action_veto: bool,
    frame_secondary_owned: bool,
    pending_space: Option<SelectionOverlaySpace>,
}

struct SelectionOverlayInput {
    id: egui::Id,
    prior: Option<SelectionOverlaySurface>,
    owned: Vec<bool>,
    primary_owned: bool,
    popup_before: bool,
    secondary_owned: bool,
    dismiss: bool,
    activation_allowed: bool,
    entry_focus: Option<egui::Id>,
    accepted_pointer_release: bool,
    accepted_at_clicks: Vec<egui::accesskit::NodeId>,
    space_candidate: Option<SelectionOverlaySpace>,
    raw_context_enter_leaf: Option<egui::Id>,
}

impl SelectionOverlayInput {
    fn id(document: &DocumentWindow) -> egui::Id {
        egui::Id::unique(("pho-docs-selection-overlay-input", document.viewport_id, &document.session_id))
    }

    fn begin(document: &DocumentWindow, ctx: &egui::Context, events: &[egui::Event]) -> Self {
        let id = Self::id(document);
        let mut route = ctx.data(|d| d.get_temp::<SelectionOverlayRoute>(id)).unwrap_or_default();
        let frame = ctx.cumulative_frame_nr();
        let first_pass = route.entry_frame != Some(frame);
        if first_pass {
            route.entry_frame = Some(frame);
            route.entry_live = route.live.take().filter(|surface| surface.fresh(ctx));
            route.frame_dismiss = false;
            route.frame_action_veto = false;
            route.frame_secondary_owned = false;
        }
        // Actual egui discard passes consume RawInput via new_input.take().
        // Start from the real already accepted generation, not the old frame
        // entry state; only surviving current raw edges may change it.
        let pass_buttons = route.buttons;
        let pass_keys = route.keys.clone();
        let visible = ctx.viewport_id() == document.viewport_id
            && ctx.input(|i| i.focused && !i.viewport().close_requested())
            && document.backstage.is_none()
            && !document.outline_view
            && !document.draft_view
            && !document.text_fallback
            && !document.command_search_open
            && !canvas_input_blocked(document);
        let popup_before = visible && route.entry_live.as_ref().is_some_and(|surface| surface.popup.is_some());
        let prior = route.entry_live.clone().filter(|_| visible && !route.frame_dismiss);
        let entry_focus = prior.as_ref().and_then(|surface| surface.focus);
        let keyboard_before = prior.as_ref().is_some_and(|surface| entry_focus.is_some_and(|focus| surface.owns_focus(ctx, focus)));
        let local_target = |target| prior.as_ref().is_some_and(|surface| surface.leaves.iter().any(|id| id.accesskit_id() == target));
        let pre_batch = ActivationBatch::actual(document, ctx);
        let now = ctx.input(|input| input.time);
        let actual_space_edges = pre_batch.clone().unwrap_or_else(|| ActivationBatch::capture(frame, ctx.cumulative_pass_nr(), events));
        // Only a fresh plain Space on the previously focused real local leaf
        // can propose a companion; finish() commits it only if that exact
        // visible leaf actually chooses a command. Any literal/release or
        // unrelated boundary in this batch ends the proposal.
        let fresh_space_down = first_pass
            && keyboard_before
            && !pass_keys.contains(&egui::Key::Space)
            && !actual_space_edges.overflow
            && matches!(actual_space_edges.edges.as_slice(), [ActivationEdge::Key { key: egui::Key::Space, pressed: true, plain: true }]);
        let space_candidate = fresh_space_down.then_some(SelectionOverlaySpace { frame, time: now });
        // A local actual AT click and a plain Escape in either order are one
        // dismissal batch, only if there is no foreign focus/physical boundary.
        let local_at_cancel = pre_batch.as_ref().is_some_and(|batch| {
            !batch.overflow
                && batch.edges.iter().any(|edge| matches!(edge, ActivationEdge::AtFocusOrClick { target, click: true } if local_target(*target)))
                && !batch.edges.iter().any(|edge| {
                    matches!(edge, ActivationEdge::FocusBoundary)
                        || matches!(edge, ActivationEdge::AtFocusOrClick { target, .. } if !local_target(*target))
                })
        });
        let mut keyboard = keyboard_before;
        let mut accepted_pointer_release = false;
        let mut accepted_at_clicks = Vec::new();
        let mut popup_owns = popup_before && !route.frame_dismiss;
        let mut dismiss = route.frame_dismiss;
        // Never dispatch a command from a repeated sizing/discarded pass.
        // An action accepted in the first actual pass remains the only winner.
        let mut activation_allowed = first_pass && !route.frame_action_veto && !document.canvas_primary_active();
        let mut owned = Vec::with_capacity(events.len());
        for event in events {
            let capture = match event {
                egui::Event::PointerButton { pos, button, pressed, .. } => {
                    let slot = &mut route.buttons[*button as usize];
                    if *pressed {
                        let inside = prior.as_ref().is_some_and(|surface| surface.rect.contains(*pos));
                        *slot = popup_owns || inside;
                        // A new physical press decides origin, not final hover.
                        keyboard = inside;
                        if !inside && (popup_owns || prior.is_some()) {
                            dismiss = true;
                            activation_allowed = false;
                            popup_owns = false;
                        }
                        *slot
                    } else {
                        let owned = std::mem::take(slot);
                        accepted_pointer_release |= owned && *button == egui::PointerButton::Primary;
                        owned
                    }
                }
                egui::Event::AccessKitActionRequest(request) => {
                    let local = prior.as_ref().is_some_and(|surface| surface.leaves.iter().any(|id| id.accesskit_id() == request.target_node));
                    if request.action == egui::accesskit::Action::Focus {
                        keyboard = local;
                        if !local {
                            activation_allowed = false;
                        }
                    }
                    if request.action == egui::accesskit::Action::Click {
                        if local {
                            accepted_at_clicks.push(request.target_node);
                        } else {
                            activation_allowed = false;
                        }
                    }
                    local
                }
                egui::Event::Key { key, pressed, repeat, modifiers, .. } => {
                    let held = route.keys.contains(key);
                    if *pressed {
                        if !*repeat {
                            route.keys.retain(|k| k != key);
                        }
                        let local_cancel = local_at_cancel && *key == egui::Key::Escape && modifiers.is_none() && !*repeat;
                        let take = if *repeat { held } else { keyboard || popup_owns || local_cancel };
                        if take && !route.keys.contains(key) {
                            route.keys.push(*key);
                        }
                        if take && *key == egui::Key::Escape && modifiers.is_none() && !*repeat {
                            dismiss = true;
                            activation_allowed = false;
                            popup_owns = false;
                            keyboard = false;
                        }
                        take
                    } else {
                        route.keys.retain(|k| k != key);
                        held
                    }
                }
                egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_) | egui::Event::Cut | egui::Event::Copy => keyboard || popup_owns,
                egui::Event::WindowFocused(false) | egui::Event::PointerGone => {
                    dismiss = true;
                    activation_allowed = false;
                    keyboard = false;
                    popup_owns = false;
                    // Do not erase release tombstones on a platform boundary.
                    false
                }
                _ => false,
            };
            // An owned secondary release cannot open a new context popup
            // after the prior surface disappeared; native-origin pair remains
            // unowned. Retain this presentation fence across discarded passes.
            if capture && matches!(event, egui::Event::PointerButton { button: egui::PointerButton::Secondary, .. }) {
                route.frame_secondary_owned = true;
            }
            owned.push(capture);
        }
        // Exact pre-Craft edges only: the locally focused prior real leaf may
        // retain a stripped activation generation, never a literal after its
        // release or a different input/focus boundary. No text is replayed.
        if let Some(batch) = &pre_batch {
            if batch.overflow || batch.edges.iter().any(|edge| matches!(edge, ActivationEdge::ClipboardConflict)) {
                activation_allowed = false;
            }
            let local_at = |target| prior.as_ref().is_some_and(|surface| surface.leaves.iter().any(|id| id.accesskit_id() == target));
            let other_boundary = |edge: &ActivationEdge| match edge {
                ActivationEdge::FocusBoundary => true,
                ActivationEdge::AtFocusOrClick { target, .. } => !local_at(*target),
                _ => false,
            };
            // A genuine locally owned AT click/focus is not a foreign focus
            // transfer. Escape has dismissal priority in either local order.
            // An unrelated AT or platform boundary never authorizes a Cancel.
            let prefix = batch.edges.iter().take_while(|edge| !other_boundary(edge));
            let raw_escape = events.iter().any(|event| matches!(event, egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }));
            let no_boundary = !batch.overflow
                && !batch.edges.iter().any(|edge| matches!(edge, ActivationEdge::FocusBoundary | ActivationEdge::AtFocusOrClick { .. }));
            if batch.edges.iter().any(|edge| matches!(edge, ActivationEdge::AtFocusOrClick { target, click: true } if !local_at(*target))) {
                activation_allowed = false;
            }
            if !raw_escape
                && !batch.overflow
                && prior.is_some()
                && (popup_before
                    || keyboard_before
                    || pass_buttons.iter().any(|held| *held)
                    || batch.edges.iter().any(|edge| matches!(edge, ActivationEdge::AtFocusOrClick { target, .. } if local_at(*target))))
            {
                let mut escape_owned = pass_keys.contains(&egui::Key::Escape);
                for edge in prefix {
                    match *edge {
                        ActivationEdge::PlainEscape { pressed: true, repeat: false } => {
                            dismiss = true;
                            activation_allowed = false;
                            escape_owned = true;
                        }
                        // Pre-Craft up may be queued for a later actual raw
                        // pass. Retire only when the matching raw release is
                        // actually delivered (or a fresh press supersedes it).
                        ActivationEdge::PlainEscape { pressed: false, .. }
                            if events.iter().any(|event| matches!(event, egui::Event::Key { key: egui::Key::Escape, pressed: false, .. })) =>
                        {
                            escape_owned = false;
                        }
                        _ => {}
                    }
                }
                route.keys.retain(|key| *key != egui::Key::Escape);
                if escape_owned {
                    route.keys.push(egui::Key::Escape);
                }
            }
            if no_boundary && keyboard_before && !dismiss {
                // #97's ordinal mapper prevents a stripped mixed batch from
                // adopting an unrelated surviving event of the same shape.
                let mut keys = pass_keys.clone();
                let mut owners = [Vec::<bool>::new(), Vec::new(), Vec::new(), Vec::new()];
                let mut literals = Vec::new();
                let mut pending = keys.contains(&egui::Key::Space);
                let index = |key: egui::Key, pressed: bool| if key == egui::Key::Space { usize::from(!pressed) } else { 2 + usize::from(!pressed) };
                for edge in &batch.edges {
                    match *edge {
                        ActivationEdge::Key { key, pressed: true, plain } => {
                            keys.retain(|stored| *stored != key);
                            if plain {
                                keys.push(key);
                            }
                            pending = plain && key == egui::Key::Space;
                            owners[index(key, true)].push(plain);
                        }
                        ActivationEdge::Key { key, pressed: false, .. } => {
                            let held = keys.contains(&key);
                            keys.retain(|stored| *stored != key);
                            pending = false;
                            owners[index(key, false)].push(held);
                        }
                        ActivationEdge::LiteralSpace => {
                            literals.push(pending);
                            pending = false;
                        }
                        _ => pending = false,
                    }
                }
                let mut totals = [0; 4];
                let mut literal_total = 0;
                for event in events {
                    match event {
                        egui::Event::Text(text) if text == " " => literal_total += 1,
                        egui::Event::Key { key, pressed, .. } if matches!(key, egui::Key::Space | egui::Key::Enter) => {
                            totals[index(*key, *pressed)] += 1
                        }
                        _ => {}
                    }
                }
                let mut ord = [0; 4];
                let mut literal_ord = 0;
                for (event, owner) in events.iter().zip(&mut owned) {
                    match event {
                        egui::Event::Text(text) if text == " " => {
                            *owner = CommandActivationInput::mapped(&literals, literal_ord, literal_total);
                            literal_ord += 1;
                        }
                        egui::Event::Key { key, pressed, .. } if matches!(key, egui::Key::Space | egui::Key::Enter) => {
                            let kind = index(*key, *pressed);
                            *owner |= CommandActivationInput::mapped(&owners[kind], ord[kind], totals[kind]);
                            ord[kind] += 1;
                        }
                        _ => {}
                    }
                }
                // A pre-Craft release without a surviving raw occurrence
                // may be a queued delayed up. Conservatively keep a bounded
                // tombstone until a real release/fresh press, not authority.
                for key in [egui::Key::Space, egui::Key::Enter] {
                    let release = index(key, false);
                    if owners[release].iter().any(|owned| *owned) && totals[release] < owners[release].len() && !keys.contains(&key) {
                        keys.push(key);
                    }
                }
                route.keys.retain(|key| !matches!(key, egui::Key::Space | egui::Key::Enter));
                route.keys.extend(keys.into_iter().filter(|key| matches!(key, egui::Key::Space | egui::Key::Enter)));
            }
        }
        // The overlay may have retired after a real nonmodal keyboard action
        // while Craft/platform delays its literal companion. Keep one bounded
        // generation, not a blanket key-held text filter. A physical release,
        // fresh key/AT/pointer/focus boundary or unrelated literal ends it.
        if let Some(pending) = route.pending_space {
            // Map the earlier literal before inspecting a matching release
            // that may also have arrived in the same raw batch.
            let keep = pending.fresh(frame, now)
                && pass_keys.contains(&egui::Key::Space)
                && SelectionOverlaySpace::map_literal(&actual_space_edges, events, &mut owned)
                && route.keys.contains(&egui::Key::Space);
            route.pending_space = keep.then_some(pending);
        }
        // A stale/ambiguous selected action must not run after surviving
        // unrelated document input changes its target in the same pass.
        activation_allowed &= !events.iter().zip(&owned).any(|(event, owned)| {
            !*owned
                && matches!(
                    event,
                    egui::Event::Text(_)
                        | egui::Event::Ime(_)
                        | egui::Event::Paste(_)
                        | egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Key { pressed: true, .. }
                        | egui::Event::PointerButton { .. }
                )
        });
        // Pinned Craft menu ownership leaves a plain Enter raw, unlike the
        // normal IconButton intent path. Only one exact prior/current local
        // leaf may accept that *actual* raw edge. No synthetic/replayed key.
        let raw_enter_seen = events.iter().any(|event| {
            matches!(event, egui::Event::Key {
            key: egui::Key::Enter, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none())
        });
        let lone_raw_enter = matches!(events, [egui::Event::Key {
            key: egui::Key::Enter, pressed: true, repeat: false, modifiers, .. }] if modifiers.is_none())
            && matches!(actual_space_edges.edges.as_slice(), [ActivationEdge::Key { key: egui::Key::Enter, pressed: true, plain: true }])
            && !actual_space_edges.overflow
            && owned.first() == Some(&true);
        if popup_before && raw_enter_seen && !lone_raw_enter {
            activation_allowed = false;
        }
        let raw_context_enter_leaf =
            (activation_allowed && popup_before && lone_raw_enter && keyboard_before && !pass_keys.contains(&egui::Key::Enter))
                .then_some(entry_focus)
                .flatten()
                .filter(|leaf| prior.as_ref().is_some_and(|surface| surface.leaves.contains(leaf)));
        route.live = None;
        route.frame_dismiss |= dismiss;
        route.frame_action_veto |= !activation_allowed;
        let primary_owned = route.buttons[egui::PointerButton::Primary as usize];
        let secondary_owned = route.frame_secondary_owned;
        ctx.data_mut(|d| d.insert_temp(id, route));
        Self {
            id,
            prior,
            owned,
            primary_owned,
            popup_before,
            secondary_owned,
            dismiss,
            activation_allowed,
            entry_focus,
            accepted_pointer_release,
            accepted_at_clicks,
            space_candidate,
            raw_context_enter_leaf,
        }
    }

    fn suppress_action(&mut self) {
        self.activation_allowed = false;
    }

    fn join(&self, status: &mut StatusCanvasInput) {
        if self.owned.len() != status.events.len() {
            return;
        }
        for ((event, owned), overlay) in status.events.iter_mut().zip(&self.owned) {
            *owned |= *overlay;
            status.shortcut_blocked |= *overlay && matches!(event, egui::Event::Key { pressed: true, .. });
        }
        status.primary_owned |= self.primary_owned;
        status.shortcut_blocked |= self.popup_before;
        if self.popup_before || self.owned.iter().any(|owned| *owned) {
            status.root_paste_capture = false;
        }
    }

    fn finish(&self, ctx: &egui::Context, shown: Option<&SelectionOverlayShown>, popup: Option<egui::Id>) -> Option<ToolbarAction> {
        let chosen = if self.activation_allowed {
            shown.and_then(|shown| {
                let prior = self.prior.as_ref()?;
                let mut clicked = shown.leaves.iter().filter(|leaf| leaf.action.is_some());
                let current_click = clicked.next();
                if clicked.next().is_some() {
                    return None;
                }
                let raw_enter = self.raw_context_enter_leaf.and_then(|id| {
                    shown.leaves.iter().find(|leaf| leaf.response.id == id && leaf.available_action.is_some() && leaf.response.has_focus())
                });
                // A real widget receipt and raw local Enter for the same
                // exact leaf are one action. Distinct receipts are ambiguous.
                let leaf = match (current_click, raw_enter) {
                    (Some(a), Some(b)) if a.response.id != b.response.id => return None,
                    (Some(a), _) | (None, Some(a)) => a,
                    (None, None) => return None,
                };
                let action = leaf.action.or(leaf.available_action)?;
                let actual_activation = self.accepted_pointer_release && leaf.response.clicked_by(egui::PointerButton::Primary)
                    || self.entry_focus == Some(leaf.response.id) && leaf.response.has_focus()
                    || self.accepted_at_clicks.contains(&leaf.response.id.accesskit_id());
                (actual_activation
                    && prior.scope == shown.scope
                    && prior.popup == popup
                    && prior.leaves.contains(&leaf.response.id)
                    && ctx.widget_rect_last_pass(leaf.response.id).is_some_and(|hit| {
                        hit.enabled && hit.sense.interactive() && hit.rect == leaf.response.rect && hit.layer_id == leaf.response.layer_id
                    }))
                .then_some(action)
            })
        } else {
            None
        };
        let live = shown.filter(|_| !self.dismiss && chosen.is_none()).map(|shown| SelectionOverlaySurface {
            rect: shown.rect,
            scope: shown.scope,
            leaves: shown.leaves.iter().map(|leaf| leaf.response.id).collect(),
            popup,
            focus: ctx.memory(|m| m.focused()),
            frame: ctx.cumulative_frame_nr(),
            pass: ctx.cumulative_pass_nr(),
        });
        ctx.data_mut(|d| {
            let mut route = d.get_temp::<SelectionOverlayRoute>(self.id).unwrap_or_default();
            route.live = live;
            route.frame_dismiss |= self.dismiss || chosen.is_some();
            route.frame_action_veto |= !self.activation_allowed || chosen.is_some();
            if chosen.is_some() && route.keys.contains(&egui::Key::Space) {
                route.pending_space = self.space_candidate;
            }
            d.insert_temp(self.id, route);
        });
        chosen
    }
}
