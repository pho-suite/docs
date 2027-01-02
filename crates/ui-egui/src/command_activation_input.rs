// Scoped QAT / Editing command activation. Craft may strip a complete
// Space down/Text/up or an entire repeated press batch before UI rendering.
// Preserve only bounded, passive pre-Craft activation metadata, never input
// text contents, and apply it only to a real current accepted command leaf.
#[derive(Clone, Copy)]
enum ActivationEdge {
    Key { key: egui::Key, pressed: bool, plain: bool },
    LiteralSpace,
    PlainEscape { pressed: bool, repeat: bool },
    AtFocusOrClick { target: egui::accesskit::NodeId, click: bool },
    Boundary,
    ClipboardConflict,
    FocusBoundary,
}

#[derive(Clone, Default)]
struct ActivationBatch {
    frame: u64,
    pass: u64,
    edges: Vec<ActivationEdge>,
    overflow: bool,
    // Separate passive presentation metadata only. FocusBoundary in the
    // existing activation router intentionally conflates several edges;
    // a genuine primary pair must not be mistaken for a competitor.
    mini_primary: bool,
    mini_competing: bool,
    mini_focus_gained: bool,
    // Exact, unmodified primary pair only. Craft can delay the Up of a
    // burst to the next frame; retain no other pointer or text payload.
    zoom_primary_pair: Option<[egui::Pos2; 2]>,
    zoom_primary_up: Option<egui::Pos2>,
    // Passive exact standalone Down, used only by local Profile ownership.
    profile_primary_down: Option<egui::Pos2>,
}

impl ActivationBatch {
    const MAX_EDGES: usize = 256;

    fn id(viewport: egui::ViewportId) -> egui::Id {
        egui::Id::unique(("pho-docs-activation-pre-craft", viewport))
    }

    fn capture(frame: u64, pass: u64, events: impl IntoIterator<Item = impl std::borrow::Borrow<egui::Event>>) -> Self {
        let mut batch = Self { frame, pass, ..Self::default() };
        let mut zoom_down = None;
        let mut zoom_up = None;
        let mut zoom_pair_conflict = false;
        for event in events {
            match event.borrow() {
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers }
                    if modifiers.is_none() && zoom_down.is_none() && zoom_up.is_none() =>
                {
                    zoom_down = Some(*pos)
                }
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers }
                    if modifiers.is_none() && zoom_up.is_none() =>
                {
                    zoom_up = Some(*pos)
                }
                egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_) => {}
                egui::Event::ModifiersChanged(modifiers) if modifiers.is_none() => {}
                _ => zoom_pair_conflict = true,
            }
            match event.borrow() {
                egui::Event::PointerButton { button: egui::PointerButton::Primary, .. } => batch.mini_primary = true,
                egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_) => {}
                egui::Event::ModifiersChanged(modifiers) if modifiers.is_none() => {}
                // Ordinary initial focus acquisition can accompany a real
                // click. A focus gain during an already held generation is
                // ambiguous and will be rejected by the presentation owner.
                egui::Event::WindowFocused(true) => batch.mini_focus_gained = true,
                _ => batch.mini_competing = true,
            }
            let edge = match event.borrow() {
                egui::Event::Key { key, pressed, modifiers, .. } if matches!(key, egui::Key::Space | egui::Key::Enter) => {
                    ActivationEdge::Key { key: *key, pressed: *pressed, plain: modifiers.is_none() }
                }
                egui::Event::Key { key: egui::Key::Escape, pressed, repeat, modifiers, .. } if modifiers.is_none() => {
                    ActivationEdge::PlainEscape { pressed: *pressed, repeat: *repeat }
                }
                egui::Event::Text(text) if text == " " => ActivationEdge::LiteralSpace,
                // Craft may strip native clipboard events from a nontext
                // focused ribbon leaf before its selected action is drawn.
                // Retain the kind only: do not replay or store the payload.
                egui::Event::Paste(_) | egui::Event::Cut => ActivationEdge::ClipboardConflict,
                egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_) => continue,
                egui::Event::ModifiersChanged(modifiers) if modifiers.is_none() => continue,
                egui::Event::AccessKitActionRequest(request)
                    if matches!(request.action, egui::accesskit::Action::Focus | egui::accesskit::Action::Click) =>
                {
                    ActivationEdge::AtFocusOrClick { target: request.target_node, click: request.action == egui::accesskit::Action::Click }
                }
                egui::Event::PointerButton { .. }
                | egui::Event::AccessKitActionRequest(_)
                | egui::Event::WindowFocused(_)
                | egui::Event::PointerGone
                | egui::Event::Touch { .. } => ActivationEdge::FocusBoundary,
                _ => ActivationEdge::Boundary,
            };
            if batch.edges.len() == Self::MAX_EDGES {
                batch.overflow = true;
                break;
            }
            batch.edges.push(edge);
        }
        if !batch.overflow && !zoom_pair_conflict {
            batch.zoom_primary_pair = zoom_down.zip(zoom_up).map(|(down, up)| [down, up]);
            batch.zoom_primary_up = zoom_down.is_none().then_some(zoom_up).flatten();
            batch.profile_primary_down = zoom_up.is_none().then_some(zoom_down).flatten();
        }
        batch
    }

    fn actual(document: &DocumentWindow, ctx: &egui::Context) -> Option<Self> {
        if ctx.viewport_id() != document.viewport_id {
            return None;
        }
        let frame = ctx.cumulative_frame_nr();
        let pass = ctx.cumulative_pass_nr();
        ctx.data(|data| data.get_temp::<Self>(Self::id(document.viewport_id))).filter(|batch| batch.frame == frame && batch.pass == pass)
    }
}

// Focus has its own physical Escape receipt. Do not reinterpret Escape as a
// command activation key or change the Space/Enter edge stream above.
#[derive(Clone, Copy)]
struct FocusEscapeEdge {
    pressed: bool,
    fresh: bool,
    plain: bool,
}

#[derive(Clone, Default)]
struct FocusEscapeBatch {
    frame: u64,
    pass: u64,
    edges: Vec<FocusEscapeEdge>,
    down: bool,
    boundary: bool,
    overflow: bool,
}

impl FocusEscapeBatch {
    fn id(viewport: egui::ViewportId) -> egui::Id {
        egui::Id::unique(("pho-docs-focus-escape-pre-craft", viewport))
    }

    fn capture(frame: u64, pass: u64, down: bool, events: &[egui::Event]) -> Self {
        let mut batch = Self { frame, pass, down, ..Self::default() };
        for event in events {
            match event {
                egui::Event::Key { key: egui::Key::Escape, pressed, repeat, modifiers, .. } => {
                    let fresh = *pressed && !*repeat && !batch.down;
                    batch.down = *pressed;
                    if batch.edges.len() == ActivationBatch::MAX_EDGES {
                        batch.overflow = true;
                    } else {
                        batch.edges.push(FocusEscapeEdge { pressed: *pressed, fresh, plain: modifiers.is_none() });
                    }
                }
                egui::Event::WindowFocused(focused) => {
                    batch.boundary = true;
                    if !focused {
                        batch.down = false;
                    }
                }
                egui::Event::PointerButton { .. } | egui::Event::AccessKitActionRequest(_) | egui::Event::PointerGone | egui::Event::Touch { .. } => {
                    batch.boundary = true
                }
                _ => {}
            }
        }
        batch
    }

    fn actual(document: &DocumentWindow, ctx: &egui::Context) -> Option<Self> {
        if ctx.viewport_id() != document.viewport_id {
            return None;
        }
        ctx.data(|data| data.get_temp::<Self>(Self::id(document.viewport_id)))
            .filter(|batch| batch.frame == ctx.cumulative_frame_nr() && batch.pass == ctx.cumulative_pass_nr())
    }

    /// Only an unambiguous local fresh press qualifies for the stripped path.
    /// Return whether that exact generation still awaits its physical release.
    fn fresh_plain(&self) -> Option<bool> {
        if self.overflow || self.boundary {
            return None;
        }
        let mut fresh = self.edges.iter().filter(|edge| edge.fresh);
        let press = fresh.next()?;
        (press.plain && fresh.next().is_none()).then_some(self.down)
    }

    /// A raw-looking fresh press is not itself enough: the integration may
    /// report repeat:false while an older physical generation is still held.
    /// Match the unique pre-Craft fresh press to its exact surviving ordinal,
    /// then only remove that generation's mapped press/repeat/release events.
    fn consume_raw(&self, events: &mut Vec<egui::Event>, pending: &mut bool) -> bool {
        let Some(still_down) = self.fresh_plain() else { return false };
        let mut fresh_press = Vec::new();
        let mut owners = [Vec::<bool>::new(), Vec::new()];
        let mut owned = false;
        for edge in &self.edges {
            if edge.fresh {
                owned = true;
            }
            if edge.pressed {
                fresh_press.push(edge.fresh);
            }
            owners[usize::from(!edge.pressed)].push(owned);
            if !edge.pressed {
                owned = false;
            }
        }
        let mut counts = [0; 2];
        for event in events.iter() {
            if let egui::Event::Key { key: egui::Key::Escape, pressed, .. } = event {
                counts[usize::from(!pressed)] += 1;
            }
        }
        // If Craft or another owner removed an unknown subset of mixed
        // ownership, no later Focus claim may strand an uncertain raw up.
        // The earlier retirement projects known removals before we get here.
        for kind in 0..2 {
            let mixed = owners[kind].iter().any(|owned| *owned) && owners[kind].iter().any(|owned| !*owned);
            if counts[kind] > owners[kind].len() || (counts[kind] > 0 && counts[kind] != owners[kind].len() && mixed) {
                return false;
            }
        }
        let mut press_index = 0;
        let confirmed = events.iter().any(|event| {
            if let egui::Event::Key { key: egui::Key::Escape, pressed: true, repeat, modifiers, .. } = event {
                let fresh = CommandActivationInput::mapped(&fresh_press, press_index, counts[0]);
                press_index += 1;
                fresh && !*repeat && modifiers.is_none()
            } else {
                false
            }
        });
        if !confirmed {
            return false;
        }
        let mut indices = [0; 2];
        events.retain(|event| {
            if let egui::Event::Key { key: egui::Key::Escape, pressed, .. } = event {
                let kind = usize::from(!pressed);
                let owned = CommandActivationInput::mapped(&owners[kind], indices[kind], counts[kind]);
                indices[kind] += 1;
                !owned
            } else {
                true
            }
        });
        *pending = still_down;
        true
    }

    /// Match surviving raw edges to the original sequence. Project the exact
    /// prior-owned removals out of the receipt as well as raw input, so a new
    /// same-pass generation is never remapped onto already removed ordinals.
    /// An ambiguous mixed subset is preserved in both views.
    fn retain_unowned(&self, events: &mut Vec<egui::Event>, pending: &mut bool) -> Self {
        if self.overflow {
            // Incomplete original order cannot authorize deleting raw input.
            *pending = false;
            return self.clone();
        }
        let mut owners = [Vec::<bool>::new(), Vec::new()];
        for edge in &self.edges {
            if edge.fresh {
                *pending = false;
            }
            owners[usize::from(!edge.pressed)].push(*pending);
            if !edge.pressed {
                *pending = false;
            }
        }
        let mut counts = [0; 2];
        for event in events.iter() {
            if let egui::Event::Key { key: egui::Key::Escape, pressed, .. } = event {
                counts[usize::from(!pressed)] += 1;
            }
        }
        let mut indices = [0; 2];
        events.retain(|event| {
            if let egui::Event::Key { key: egui::Key::Escape, pressed, .. } = event {
                let kind = usize::from(!pressed);
                let owned = CommandActivationInput::mapped(&owners[kind], indices[kind], counts[kind]);
                indices[kind] += 1;
                !owned
            } else {
                true
            }
        });
        let project =
            |kind: usize| counts[kind] == owners[kind].len() || (counts[kind] <= owners[kind].len() && owners[kind].iter().all(|owned| *owned));
        let mut projected = self.clone();
        let mut indices = [0; 2];
        projected.edges.retain(|edge| {
            let kind = usize::from(!edge.pressed);
            let owned = owners[kind][indices[kind]];
            indices[kind] += 1;
            !(project(kind) && owned)
        });
        projected
    }
}

/// Install before the pinned Craft runtime. This input hook never changes
/// RawInput, claims no event, and keeps only per-viewport bounded edge markers.
pub(crate) struct CommandActivationPreInput;

impl egui::Plugin for CommandActivationPreInput {
    fn debug_name(&self) -> &'static str {
        "pho-docs-command-activation-input"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let viewport = input.viewport_id;
        let batch = ActivationBatch::capture(ctx.cumulative_frame_nr_for(viewport), ctx.cumulative_pass_nr_for(viewport), &input.events);
        let frame = ctx.cumulative_frame_nr_for(viewport);
        let pass = ctx.cumulative_pass_nr_for(viewport);
        ctx.data_mut(|data| {
            data.insert_temp(ActivationBatch::id(viewport), batch);
            let id = FocusEscapeBatch::id(viewport);
            let down = data.get_temp::<FocusEscapeBatch>(id).is_some_and(|batch| batch.down);
            let mut focus = FocusEscapeBatch::capture(frame, pass, down && input.focused, &input.events);
            if !input.focused {
                focus.boundary = true;
                focus.down = false;
            }
            data.insert_temp(id, focus);
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CommandActivationReceipt {
    leaf: egui::Id,
    action: ToolbarAction,
}

#[derive(Clone, Copy)]
struct DelayedSpace {
    owner: CommandActivationReceipt,
    frame: u64,
}

#[derive(Clone, Default)]
struct CommandActivationInput {
    frame: Option<u64>,
    pass: u64,
    entry: Option<egui::Id>,
    observed: Option<CommandActivationReceipt>,
    accepted: Vec<CommandActivationReceipt>,
    owner: Option<CommandActivationReceipt>,
    keys: Vec<egui::Key>,
    delayed: Option<DelayedSpace>,
    entry_owner: Option<CommandActivationReceipt>,
    entry_keys: Vec<egui::Key>,
    entry_delayed: Option<DelayedSpace>,
}

impl CommandActivationInput {
    fn id(document: &DocumentWindow) -> egui::Id {
        egui::Id::unique(("pho-docs-command-activation", &document.session_id))
    }

    fn begin(document: &DocumentWindow, ctx: &egui::Context, events: &[egui::Event]) {
        let id = Self::id(document);
        let mut route = ctx.data(|data| data.get_temp::<Self>(id)).unwrap_or_default();
        let frame = ctx.cumulative_frame_nr();
        if route.frame != Some(frame) {
            route.entry_keys = route.keys.clone();
            route.entry_owner = route.owner;
            route.entry_delayed = route.delayed;
            route.frame = Some(frame);
        }
        route.pass = ctx.cumulative_pass_nr();
        route.entry = ctx.memory(|memory| memory.focused());
        route.observed = None;
        route.accepted.clear();
        // Even an early return to Backstage retires the captured generation.
        // finish() will reconsider this exact snapshot only if the editor draws.
        let batch = ActivationBatch::actual(document, ctx).unwrap_or_else(|| ActivationBatch::capture(frame, route.pass, events));
        route.keys = route.entry_keys.clone();
        route.owner = route.entry_owner;
        route.delayed = None;
        for edge in &batch.edges {
            match edge {
                ActivationEdge::Key { key, pressed: false, .. } => route.keys.retain(|stored| stored != key),
                ActivationEdge::FocusBoundary | ActivationEdge::AtFocusOrClick { .. } => route.owner = None,
                _ => {}
            }
        }
        if route.keys.is_empty() {
            route.owner = None;
        }
        ctx.data_mut(|data| data.insert_temp(id, route));
    }

    fn observe(document: &DocumentWindow, response: &egui::Response, action: ToolbarAction, clicked: bool, held: bool) {
        let ctx = &response.ctx;
        // Independent sizing/measurement contexts have no matching begin
        // receipt. Require actual current focus and the exact prior live hit.
        if ctx.viewport_id() != document.viewport_id
            || !response.enabled()
            || !response.has_focus()
            || !ctx
                .widget_rect_last_pass(response.id)
                .is_some_and(|prior| prior.enabled && prior.sense.interactive() && prior.rect == response.rect && prior.layer_id == response.layer_id)
        {
            return;
        }
        let frame = ctx.cumulative_frame_nr();
        let pass = ctx.cumulative_pass_nr();
        let keyboard = clicked && !held && !response.clicked_by(egui::PointerButton::Primary);
        ctx.data_mut(|data| {
            let id = Self::id(document);
            if let Some(mut route) = data.get_temp::<Self>(id)
                && route.frame == Some(frame)
                && route.pass == pass
                && route.entry == Some(response.id)
            {
                let receipt = CommandActivationReceipt { leaf: response.id, action };
                route.observed = Some(receipt);
                if keyboard {
                    route.accepted.push(receipt);
                }
                data.insert_temp(id, route);
            }
        });
    }

    /// Map the exact ordinal when Craft preserved the count. If it removed a
    /// subset, a surviving occurrence can only be adopted when every original
    /// occurrence had this owner. An ambiguous mixed count is never guessed.
    fn mapped(owners: &[bool], index: usize, remaining_count: usize) -> bool {
        if owners.len() == remaining_count {
            owners.get(index).copied().unwrap_or(false)
        } else {
            remaining_count <= owners.len() && !owners.is_empty() && owners.iter().all(|owned| *owned)
        }
    }

    /// Join only per-event flags into the existing ordered canvas snapshot.
    /// False rejects an ambiguous toolbar Select All rather than selecting
    /// the whole document immediately before unowned text can replace it.
    fn finish(document: &DocumentWindow, ctx: &egui::Context, action: Option<ToolbarAction>, canvas: &mut StatusCanvasInput) -> bool {
        let id = Self::id(document);
        let Some(mut route) = ctx.data(|data| data.get_temp::<Self>(id)) else { return true };
        let frame = ctx.cumulative_frame_nr();
        let batch = ActivationBatch::actual(document, ctx)
            .unwrap_or_else(|| ActivationBatch::capture(frame, ctx.cumulative_pass_nr(), canvas.events.iter().map(|(event, _)| event)));
        let current = route.observed.filter(|leaf| ctx.memory(|memory| memory.has_focus(leaf.leaf)));
        let accepted_receipt =
            (route.accepted.len() == 1).then(|| route.accepted[0]).filter(|leaf| current == Some(*leaf) && Some(leaf.action) == action);
        let focus_boundary = batch.edges.iter().any(|edge| matches!(edge, ActivationEdge::FocusBoundary | ActivationEdge::AtFocusOrClick { .. }));
        let accepted = accepted_receipt.filter(|_| !focus_boundary && !batch.overflow);
        let previous_owner = route.entry_owner.filter(|owner| current == Some(*owner) && !focus_boundary && !batch.overflow);
        let mut keys = route.entry_keys.clone();
        let mut owner = previous_owner;
        let mut pending = route.entry_delayed.is_some_and(|delayed| {
            current == Some(delayed.owner) && previous_owner == Some(delayed.owner) && delayed.frame.checked_add(1) == Some(frame)
        });
        let mut current_pending = false;
        let mut fresh_grant = accepted;
        let mut ambiguous = false;
        let mut literals = Vec::new();
        // At most four possible raw key kinds: Space/Enter down/up. Keep the
        // exact ordered ownership per kind without copying any document text.
        let mut key_owners = [Vec::<bool>::new(), Vec::new(), Vec::new(), Vec::new()];
        let key_index = |key: egui::Key, pressed: bool| if key == egui::Key::Space { usize::from(!pressed) } else { 2 + usize::from(!pressed) };
        for edge in &batch.edges {
            match *edge {
                ActivationEdge::Key { key, pressed: true, plain } => {
                    let repeated = owner.is_some() && keys.contains(&key);
                    let fresh = plain && !repeated && keys.is_empty() && fresh_grant.is_some();
                    let actual = plain && (repeated || fresh);
                    if fresh {
                        owner = fresh_grant.take();
                    } else if repeated {
                        // A repeated accepted press is the same generation,
                        // not permission for another fresh down in this pass.
                        fresh_grant = None;
                    }
                    ambiguous |= accepted.is_some() && !actual;
                    keys.retain(|stored| *stored != key);
                    if actual {
                        keys.push(key);
                    }
                    pending = actual && key == egui::Key::Space;
                    current_pending = pending;
                    key_owners[key_index(key, true)].push(actual);
                }
                ActivationEdge::Key { key, pressed: false, .. } => {
                    let owned = keys.contains(&key);
                    keys.retain(|stored| *stored != key);
                    key_owners[key_index(key, false)].push(owned);
                    // Release ends this physical generation. Do not adopt
                    // a separate literal after it as an activation companion.
                    if key == egui::Key::Space {
                        pending = false;
                        current_pending = false;
                    }
                }
                ActivationEdge::LiteralSpace => {
                    literals.push(pending);
                    pending = false;
                    current_pending = false;
                }
                ActivationEdge::Boundary
                | ActivationEdge::FocusBoundary
                | ActivationEdge::AtFocusOrClick { .. }
                | ActivationEdge::ClipboardConflict
                | ActivationEdge::PlainEscape { .. } => {
                    pending = false;
                    current_pending = false;
                    fresh_grant = None;
                }
            }
        }

        let count = canvas.events.iter().filter(|(event, _)| matches!(event, egui::Event::Text(text) if text == " ")).count();
        let mut count_keys = [0; 4];
        for (event, _) in &canvas.events {
            if let egui::Event::Key { key, pressed, .. } = event
                && matches!(key, egui::Key::Space | egui::Key::Enter)
            {
                count_keys[key_index(*key, *pressed)] += 1;
            }
        }
        let mut index = 0;
        let mut key_indices = [0; 4];
        let mut unowned_change = false;
        for (event, owned) in &mut canvas.events {
            match event {
                egui::Event::Text(text) if text == " " => {
                    *owned |= !batch.overflow && Self::mapped(&literals, index, count);
                    index += 1;
                    unowned_change |= !*owned;
                }
                egui::Event::Key { key, pressed, .. } if matches!(key, egui::Key::Space | egui::Key::Enter) => {
                    let kind = key_index(*key, *pressed);
                    *owned |= Self::mapped(&key_owners[kind], key_indices[kind], count_keys[kind]);
                    key_indices[kind] += 1;
                    unowned_change |= *pressed && !*owned;
                }
                egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_) | egui::Event::Cut => unowned_change |= !*owned,
                egui::Event::Key { key, pressed: true, .. } if lok_key_code(*key).is_some() => unowned_change |= !*owned,
                _ => {}
            }
        }
        route.delayed = if pending && current_pending && keys.contains(&egui::Key::Space) && !batch.overflow {
            owner.map(|owner| DelayedSpace { owner, frame })
        } else {
            None
        };
        route.keys = keys;
        route.owner = if route.keys.is_empty() && route.delayed.is_none() { None } else { owner };
        ctx.data_mut(|data| data.insert_temp(id, route));

        // No broad text fence or changed global shortcut policy. An accepted
        // toolbar Select All with ambiguous mixed input must not introduce
        // a new selection before unrelated genuine editor input, regardless
        // whether its source was keyboard, AT, or pointer.
        let clipboard_conflict = batch.edges.iter().any(|edge| matches!(edge, ActivationEdge::ClipboardConflict));
        !(action == Some(ToolbarAction::SelectAll) && (unowned_change || ambiguous || clipboard_conflict || batch.overflow))
    }
}
