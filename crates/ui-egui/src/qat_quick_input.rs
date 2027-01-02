// The QAT quick popup changes only local preference membership. A real prior
// trigger/menu surface owns its input, and matching releases survive retirement.
const QAT_QUICK_COMMANDS: [CommandId; 5] = [CommandId::NewBlank, CommandId::Save, CommandId::PrintPreview, CommandId::Undo, CommandId::Redo];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QatQuickChoice {
    Toggle(CommandId, bool),
    More,
}

#[derive(Clone, Copy)]
struct QatQuickLeaf {
    id: egui::Id,
    rect: egui::Rect,
    layer: egui::LayerId,
    choice: Option<QatQuickChoice>,
    enabled: bool,
}

#[derive(Clone)]
struct QatQuickSurface {
    trigger: QatQuickLeaf,
    rows: Vec<QatQuickLeaf>,
    popup: Option<egui::Rect>,
    focus: Option<egui::Id>,
    frame: u64,
    pass: u64,
}

impl QatQuickSurface {
    fn fresh(&self, ctx: &egui::Context) -> bool {
        self.frame.checked_add(1) == Some(ctx.cumulative_frame_nr()) && self.pass.checked_add(1) == Some(ctx.cumulative_pass_nr())
    }

    fn leaves(&self) -> impl Iterator<Item = QatQuickLeaf> + '_ {
        std::iter::once(self.trigger).chain(self.rows.iter().copied())
    }

    fn hit(&self, pos: egui::Pos2) -> Option<egui::Id> {
        self.leaves().find(|leaf| leaf.enabled && leaf.rect.is_positive() && leaf.rect.contains(pos)).map(|leaf| leaf.id)
    }

    fn local(&self, id: egui::accesskit::NodeId) -> Option<egui::Id> {
        self.leaves().find(|leaf| leaf.enabled && leaf.rect.is_positive() && leaf.id.accesskit_id() == id).map(|leaf| leaf.id)
    }
}

#[derive(Clone, Copy)]
struct QatQuickPointer {
    owned: bool,
    leaf: Option<egui::Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QatQuickActivation {
    Pointer(egui::Id),
    At(egui::Id),
    Key(egui::Id, egui::Key),
}

impl QatQuickActivation {
    fn id(self) -> egui::Id {
        match self {
            Self::Pointer(id) | Self::At(id) | Self::Key(id, _) => id,
        }
    }
}

#[derive(Clone, Default)]
struct QatQuickRoute {
    live: Option<QatQuickSurface>,
    entry: Option<QatQuickSurface>,
    frame: Option<u64>,
    dismissed: bool,
    veto: bool,
    epoch: u64,
    buttons: [Option<QatQuickPointer>; egui::NUM_POINTER_BUTTONS],
    keys: Vec<egui::Key>,
    down: Vec<egui::Key>,
    pending_space: Option<SelectionOverlaySpace>,
}

struct QatQuickFrame {
    id: egui::Id,
    route: QatQuickRoute,
    prior: Option<QatQuickSurface>,
    owned: Vec<bool>,
    activation: Option<QatQuickActivation>,
    popup_before: bool,
    foreground: bool,
    dismissal: bool,
    escape: bool,
    direction: i8,
    choice: Option<QatQuickChoice>,
    trigger_hit: bool,
    first_pass: bool,
    primary_input: Option<ScopedPrimaryInput>,
}

fn qat_quick_id(document: &DocumentWindow) -> egui::Id {
    egui::Id::unique(("pho-docs-qat-quick", document.viewport_id, &document.session_id))
}

fn qat_quick_allowed(document: &DocumentWindow, ctx: &egui::Context) -> bool {
    ctx.viewport_id() == document.viewport_id
        && ctx.input(|i| i.focused && !i.viewport().close_requested())
        && document.backstage.is_none()
        && !document.text_fallback
        && !document.focus_mode
        && !document.read_only_view
        && !document.draft_view
        && !document.outline_view
        && !document.key_tips
        && !document.command_search_open
        && !modal_overlay_open(document)
}

// Consult only the prior actually registered QAT surface, not popup
// memory, before a competing Ribbon Display foreground can be granted.
fn qat_quick_prior_popup_live(document: &DocumentWindow, ctx: &egui::Context) -> bool {
    let frame = ctx.cumulative_frame_nr();
    let route = ctx.data(|data| data.get_temp::<QatQuickRoute>(qat_quick_id(document))).unwrap_or_default();
    if route.frame == Some(frame) {
        route.entry.is_some_and(|surface| surface.popup.is_some())
    } else {
        route.live.is_some_and(|surface| surface.fresh(ctx) && surface.popup.is_some())
    }
}

impl QatQuickFrame {
    /// Pointer/AT authority must also agree with the exact passive pre-Craft
    /// receipt. Craft can strip clipboard/text/foreign edges before our raw
    /// snapshot. A distinct unobserved edge never authorizes membership.
    fn pre_competes(activation: QatQuickActivation, batch: &ActivationBatch, events: &[egui::Event], owned: &[bool]) -> bool {
        if batch.overflow {
            return true;
        }
        let mut at_clicks = 0;
        let mut boundaries = 0;
        let mut releases = [0; 3];
        for edge in &batch.edges {
            match *edge {
                ActivationEdge::AtFocusOrClick { target, click } => {
                    if !matches!(activation, QatQuickActivation::At(id) if id.accesskit_id() == target) {
                        return true;
                    }
                    at_clicks += usize::from(click);
                }
                ActivationEdge::FocusBoundary => boundaries += 1,
                ActivationEdge::Key { key, pressed: false, .. } => releases[usize::from(key == egui::Key::Enter)] += 1,
                ActivationEdge::PlainEscape { pressed: false, .. } => releases[2] += 1,
                // Includes stripped ClipboardConflict, non-space Text/IME,
                // fresh key generations, literals, and foreign host input.
                _ => return true,
            }
        }
        let mut raw_boundaries = 0;
        let mut raw_releases = [0; 3];
        for (event, owner) in events.iter().zip(owned) {
            match event {
                egui::Event::PointerButton { pressed, .. } => {
                    if !*owner || matches!(activation, QatQuickActivation::At(_)) && *pressed {
                        return true;
                    }
                    raw_boundaries += 1;
                }
                egui::Event::Key { key, pressed: false, .. } if matches!(key, egui::Key::Space | egui::Key::Enter | egui::Key::Escape) => {
                    if !*owner {
                        return true;
                    }
                    let kind = match key {
                        egui::Key::Space => 0,
                        egui::Key::Enter => 1,
                        _ => 2,
                    };
                    raw_releases[kind] += 1;
                }
                egui::Event::WindowFocused(_) | egui::Event::PointerGone | egui::Event::Touch { .. } => return true,
                egui::Event::AccessKitActionRequest(request)
                    if !matches!(request.action, egui::accesskit::Action::Focus | egui::accesskit::Action::Click) =>
                {
                    return true;
                }
                _ => {}
            }
        }
        at_clicks != usize::from(matches!(activation, QatQuickActivation::At(_))) || raw_boundaries != boundaries || raw_releases != releases
    }

    fn begin(
        document: &DocumentWindow,
        ctx: &egui::Context,
        events: &[egui::Event],
        escape_batch: Option<&FocusEscapeBatch>,
        display_prior: bool,
    ) -> Self {
        let id = qat_quick_id(document);
        ScopedPrimaryRelease::begin(ctx, id);
        let mut route = ctx.data(|d| d.get_temp::<QatQuickRoute>(id)).unwrap_or_default();
        let frame = ctx.cumulative_frame_nr();
        let first_pass = route.frame != Some(frame);
        if first_pass {
            route.frame = Some(frame);
            route.entry = route.live.take().filter(|surface| surface.fresh(ctx));
            route.dismissed = false;
            route.veto = false;
        }
        // Prior popup retains this pass's dismissal authority, even when egui
        // has already closed its memory on the raw input hook.
        let visible = qat_quick_allowed(document, ctx) && !display_prior;
        let popup_before = route.entry.as_ref().is_some_and(|surface| surface.popup.is_some());
        let prior = route.entry.clone().filter(|_| visible && !route.dismissed);
        let focused = prior
            .as_ref()
            .and_then(|surface| surface.focus)
            .filter(|focus| prior.as_ref().is_some_and(|surface| surface.leaves().any(|leaf| leaf.enabled && leaf.id == *focus)));
        let active_popup = visible && popup_before && !route.dismissed;
        let canvas_busy = document.canvas_primary_active() || !document.command_search_canvas_keys.is_empty();
        let mut candidates = Vec::new();
        let mut veto = route.veto || !first_pass || !visible || canvas_busy;
        let mut dismiss = route.dismissed || popup_before && !visible;
        let mut escape = false;
        let mut direction = 0;
        let mut foreground = popup_before;
        let mut owned = vec![false; events.len()];
        let mut local_keyboard = active_popup;
        let start_keys = route.keys.clone();
        let start_down = route.down.clone();
        for (event, owner) in events.iter().zip(&mut owned) {
            match event {
                egui::Event::PointerButton { pos, button, pressed, .. } => {
                    let slot = &mut route.buttons[*button as usize];
                    if *pressed {
                        let leaf = prior.as_ref().and_then(|surface| surface.hit(*pos));
                        // Never adopt an already accepted canvas primary hold.
                        let own = (active_popup || leaf.is_some()) && !(*button == egui::PointerButton::Primary && document.canvas_primary_active());
                        *slot = Some(QatQuickPointer { owned: own, leaf });
                        *owner = own;
                        foreground |= own;
                        if active_popup && leaf.is_none() && !prior.as_ref().and_then(|surface| surface.popup).is_some_and(|rect| rect.contains(*pos))
                        {
                            dismiss = true;
                            veto = true;
                        }
                        if !own || *button != egui::PointerButton::Primary {
                            veto = true;
                        }
                        local_keyboard = active_popup || leaf.is_some();
                    } else {
                        let held = slot.take();
                        *owner = held.is_some_and(|press| press.owned);
                        foreground |= *owner;
                        if *owner && *button == egui::PointerButton::Primary {
                            let leaf = prior.as_ref().and_then(|surface| surface.hit(*pos));
                            if let Some(leaf) = leaf.filter(|id| held.and_then(|press| press.leaf) == Some(*id)) {
                                candidates.push(QatQuickActivation::Pointer(leaf));
                            } else {
                                veto = true;
                            }
                        } else if !*owner {
                            veto = true;
                        }
                    }
                }
                egui::Event::AccessKitActionRequest(request) => {
                    let local = prior.as_ref().and_then(|surface| surface.local(request.target_node));
                    *owner = local.is_some();
                    if request.action == egui::accesskit::Action::Focus {
                        local_keyboard = active_popup || local.is_some();
                        veto |= local.is_none();
                    } else if request.action == egui::accesskit::Action::Click {
                        if let Some(leaf) = local {
                            candidates.push(QatQuickActivation::At(leaf));
                        } else {
                            veto = true;
                        }
                    } else {
                        veto = true;
                    }
                }
                egui::Event::Key { key, pressed, repeat, modifiers, .. }
                    if !matches!(key, egui::Key::Space | egui::Key::Enter | egui::Key::Escape) =>
                {
                    let held = route.keys.contains(key);
                    if *pressed {
                        let fresh = !*repeat && !route.down.contains(key);
                        if fresh {
                            route.keys.retain(|stored| stored != key);
                            if active_popup && !document.command_search_canvas_keys.contains(key) {
                                route.keys.push(*key);
                            }
                        }
                        *owner = if fresh { route.keys.contains(key) } else { held };
                        if !route.down.contains(key) {
                            route.down.push(*key);
                        }
                        if fresh && *owner {
                            let step = match (*key, *modifiers) {
                                (egui::Key::Tab, egui::Modifiers::SHIFT) | (egui::Key::ArrowUp, egui::Modifiers::NONE) => -1,
                                (egui::Key::ArrowDown | egui::Key::Tab, egui::Modifiers::NONE) => 1,
                                _ => 0,
                            };
                            if step != 0 && direction == 0 {
                                direction = step;
                            } else {
                                veto = true;
                            }
                        } else {
                            veto = true;
                        }
                    } else {
                        *owner = held;
                        route.down.retain(|stored| stored != key);
                        route.keys.retain(|stored| stored != key);
                        veto |= !*owner;
                    }
                }
                egui::Event::Text(text) if text == " " => {} // exact pre-Craft literal below
                egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_) | egui::Event::Copy | egui::Event::Cut => {
                    *owner = active_popup;
                    veto = true;
                }
                egui::Event::WindowFocused(false) | egui::Event::PointerGone => {
                    dismiss = true;
                    veto = true;
                    // Platform loss ends physical continuity, not a previously
                    // accepted release tombstone.
                    route.down.clear();
                    route.pending_space = None;
                }
                _ => {}
            }
        }
        // A genuine fresh Space/Enter only activates a prior focused leaf.
        // The passive pre-Craft stream preserves stripped edges, never input
        // text itself. Other raw origins and mixed ordinals fail closed.
        let pre = ActivationBatch::actual(document, ctx).or_else(|| {
            ctx.plugin_opt::<CommandActivationPreInput>().is_none().then(|| ActivationBatch::capture(frame, ctx.cumulative_pass_nr(), events))
        });
        if let Some(batch) = &pre {
            if batch.overflow {
                veto = true;
            } else {
                let only_keys = batch.edges.iter().all(|edge| matches!(edge, ActivationEdge::Key { .. } | ActivationEdge::LiteralSpace));
                let mut key_owners = [Vec::<bool>::new(), Vec::new(), Vec::new(), Vec::new()];
                let mut literals = Vec::new();
                let index = |key: egui::Key, pressed: bool| if key == egui::Key::Space { usize::from(!pressed) } else { 2 + usize::from(!pressed) };
                let mut pending = start_keys.contains(&egui::Key::Space) && local_keyboard;
                for edge in &batch.edges {
                    match *edge {
                        ActivationEdge::Key { key, pressed: true, plain } => {
                            let fresh = !route.down.contains(&key);
                            if fresh {
                                route.keys.retain(|stored| *stored != key);
                                if (active_popup || plain && focused.is_some()) && !document.command_search_canvas_keys.contains(&key) {
                                    route.keys.push(key);
                                }
                                route.down.push(key);
                            }
                            let take = route.keys.contains(&key);
                            key_owners[index(key, true)].push(take);
                            pending = take && key == egui::Key::Space;
                            if take
                                && fresh
                                && plain
                                && only_keys
                                && let Some(focus) = focused
                            {
                                candidates.push(QatQuickActivation::Key(focus, key));
                            } else if !take || fresh {
                                veto = true;
                            }
                        }
                        ActivationEdge::Key { key, pressed: false, .. } => {
                            key_owners[index(key, false)].push(route.keys.contains(&key));
                            route.down.retain(|stored| *stored != key);
                            pending = false;
                        }
                        ActivationEdge::LiteralSpace => {
                            literals.push(pending || active_popup);
                            pending = false;
                        }
                        _ => pending = false,
                    }
                }
                let mut totals = [0; 4];
                let mut literal_total = 0;
                for event in events {
                    match event {
                        egui::Event::Key { key, pressed, .. } if matches!(key, egui::Key::Space | egui::Key::Enter) => {
                            totals[index(*key, *pressed)] += 1
                        }
                        egui::Event::Text(text) if text == " " => literal_total += 1,
                        _ => {}
                    }
                }
                let mut ord = [0; 4];
                let mut literal_ord = 0;
                for (event, owner) in events.iter().zip(&mut owned) {
                    match event {
                        egui::Event::Key { key, pressed, .. } if matches!(key, egui::Key::Space | egui::Key::Enter) => {
                            let kind = index(*key, *pressed);
                            *owner = CommandActivationInput::mapped(&key_owners[kind], ord[kind], totals[kind]);
                            ord[kind] += 1;
                        }
                        egui::Event::Text(text) if text == " " => {
                            *owner = CommandActivationInput::mapped(&literals, literal_ord, literal_total);
                            literal_ord += 1;
                        }
                        _ => {}
                    }
                }
                for key in [egui::Key::Space, egui::Key::Enter] {
                    let release = index(key, false);
                    if totals[release] == key_owners[release].len() && !route.down.contains(&key) {
                        route.keys.retain(|stored| *stored != key);
                    }
                }
                if let Some(pending) = route.pending_space {
                    let keep = pending.fresh(frame, ctx.input(|i| i.time))
                        && start_keys.contains(&egui::Key::Space)
                        && SelectionOverlaySpace::map_literal(batch, events, &mut owned)
                        && route.keys.contains(&egui::Key::Space);
                    route.pending_space = keep.then_some(pending);
                }
            }
        } else {
            veto = true;
        }
        // Escape has its own physical pre-Craft receipt (including true
        // freshness and modifiers); a prior Canvas generation is never adopted.
        if let Some(batch) = escape_batch.filter(|batch| !batch.overflow) {
            let mut flags = [Vec::<bool>::new(), Vec::new()];
            let mut take = start_keys.contains(&egui::Key::Escape);
            let mut last_owned_release = false;
            for edge in &batch.edges {
                if edge.fresh {
                    last_owned_release = false;
                    take = active_popup && edge.plain && !document.command_search_canvas_keys.contains(&egui::Key::Escape);
                    if take {
                        dismiss = true;
                        escape = true;
                        veto = true;
                    }
                }
                flags[usize::from(!edge.pressed)].push(take);
                if !edge.pressed {
                    last_owned_release = take;
                    take = false;
                }
            }
            let mut counts = [0; 2];
            for event in events {
                if let egui::Event::Key { key: egui::Key::Escape, pressed, .. } = event {
                    counts[usize::from(!pressed)] += 1;
                }
            }
            let mut ord = [0; 2];
            for (event, owner) in events.iter().zip(&mut owned) {
                if let egui::Event::Key { key: egui::Key::Escape, pressed, .. } = event {
                    let kind = usize::from(!pressed);
                    *owner = CommandActivationInput::mapped(&flags[kind], ord[kind], counts[kind]);
                    ord[kind] += 1;
                }
            }
            // Keep a stripped release tombstone until its actual delayed raw Up
            // or a new fresh generation, as in other local input routes.
            take |= last_owned_release && counts[1] < flags[1].len() && flags[1].iter().all(|owned| *owned);
            route.keys.retain(|key| *key != egui::Key::Escape);
            if take {
                route.keys.push(egui::Key::Escape);
            }
        }
        // No action can compete with foreign editor inputs or another actual
        // activation. A popup's outside dismissal remains owned this frame.
        veto |= dismiss
            || direction != 0 && !candidates.is_empty()
            || events.iter().zip(&owned).any(|(event, owned)| {
                !*owned
                    && matches!(
                        event,
                        egui::Event::PointerButton { .. }
                            | egui::Event::Key { .. }
                            | egui::Event::Text(_)
                            | egui::Event::Ime(_)
                            | egui::Event::Paste(_)
                            | egui::Event::Copy
                            | egui::Event::Cut
                    )
            });
        if candidates.len() == 1
            && let Some(candidate) = candidates.first().copied()
            && matches!(candidate, QatQuickActivation::At(_))
        {
            veto |= pre.as_ref().is_none_or(|batch| Self::pre_competes(candidate, batch, events, &owned));
        }
        // A pointer candidate remains provisional until its actual current
        // leaf proves the exact ordinary pair or scoped held-tail release.
        let primary_input = ScopedPrimaryInput::capture(ctx, pre.as_ref(), events);
        if veto {
            direction = 0;
        }
        veto |= candidates.len() != 1;
        let activation = if veto { None } else { candidates.first().copied() };
        if let Some(QatQuickActivation::Key(_, egui::Key::Space)) = activation
            && pre
                .as_ref()
                .is_some_and(|batch| matches!(batch.edges.as_slice(), [ActivationEdge::Key { key: egui::Key::Space, pressed: true, plain: true }]))
            && !start_down.contains(&egui::Key::Space)
        {
            route.pending_space = Some(SelectionOverlaySpace { frame, time: ctx.input(|i| i.time) });
        }
        route.dismissed |= dismiss;
        // Only a real candidate/dismissal stamps this frame; idle discarded
        // passes do not reauthorize an action or erase accepted tombstones.
        route.veto |= dismiss || !candidates.is_empty() || direction != 0;
        Self {
            id,
            route,
            prior,
            owned,
            activation,
            popup_before,
            foreground,
            dismissal: dismiss,
            escape,
            direction,
            choice: None,
            trigger_hit: false,
            first_pass,
            primary_input,
        }
    }

    fn observe_primary(&self, document: &DocumentWindow, response: &egui::Response, visible: bool) {
        let exact_held_leaf = self.route.buttons[egui::PointerButton::Primary as usize]
            .is_some_and(|press| press.owned && press.leaf == Some(response.id))
            && self.prior.as_ref().is_some_and(|surface| {
                surface
                    .leaves()
                    .any(|leaf| leaf.enabled && leaf.id == response.id && leaf.rect == response.interact_rect && leaf.layer == response.layer_id)
            });
        let eligible = exact_held_leaf
            && !self.dismissal
            && !document.canvas_primary_active()
            && document.command_search_canvas_keys.is_empty()
            && response.ctx.viewport_id() == document.viewport_id;
        ScopedPrimaryRelease::observe(&response.ctx, self.id, response, eligible, visible, self.primary_input.as_ref());
    }

    fn accept(&self, response: &egui::Response) -> bool {
        self.first_pass
            && response.enabled()
            && self.activation.is_some_and(|activation| {
                let leaf = self.prior.as_ref().and_then(|prior| prior.leaves().find(|leaf| leaf.id == activation.id() && leaf.enabled));
                let exact = leaf.is_some_and(|leaf| {
                    response.id == leaf.id
                        && response.layer_id == leaf.layer
                        && response.interact_rect == leaf.rect
                        && leaf.rect.is_positive()
                        && response.ctx.widget_rect_last_pass(leaf.id).is_some_and(|widget| {
                            widget.enabled && widget.visible && widget.layer_id == leaf.layer && widget.interact_rect == leaf.rect
                        })
                });
                exact
                    && match activation {
                        QatQuickActivation::Pointer(_) => {
                            self.primary_input.as_ref().is_some_and(|input| ScopedPrimaryRelease::allows(&response.ctx, self.id, response, input))
                        }
                        QatQuickActivation::At(_) => response.clicked(),
                        // The actual raw/pre-Craft focused local key can be stripped
                        // before egui's Response, never synthesize or replay it.
                        QatQuickActivation::Key(_, _) => true,
                    }
            })
    }

    fn retire(&mut self, ctx: &egui::Context) {
        ScopedPrimaryRelease::retire(ctx, self.id);
        if let Some(surface) = self.route.live.take().or_else(|| self.route.entry.clone()) {
            egui::Popup::close_id(ctx, surface.trigger.id.with("popup"));
            for leaf in surface.leaves() {
                if ctx.memory(|m| m.has_focus(leaf.id)) {
                    ctx.memory_mut(|m| m.surrender_focus(leaf.id));
                }
            }
        }
        self.route.dismissed |= self.popup_before;
        self.choice = None;
    }

    fn persist(&self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(self.id, self.route.clone()));
    }

    fn join(&self, status: &mut StatusCanvasInput) {
        debug_assert_eq!(status.events.len(), self.owned.len());
        for ((_, owned), quick_owned) in status.events.iter_mut().zip(&self.owned) {
            *owned |= *quick_owned;
        }
        status.shortcut_blocked |= self.foreground;
        status.primary_owned |= self.route.buttons[egui::PointerButton::Primary as usize].is_some_and(|press| press.owned);
    }
}

#[cfg(test)]
fn qat_quick_menu_open(document: &DocumentWindow, ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<QatQuickRoute>(qat_quick_id(document)))
        .and_then(|route| route.live)
        .is_some_and(|surface| surface.popup.is_some() && egui::Popup::is_id_open(ctx, surface.trigger.id.with("popup")))
}

fn qat_quick_menu_row(ui: &mut Ui, label: &str, width: f32, checked: Option<bool>, enabled: bool) -> egui::Response {
    let tokens = theme::tokens(ui);
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
            response.widget_info(|| {
                if let Some(checked) = checked {
                    egui::WidgetInfo::selected(egui::Role::CheckBox, response.enabled(), checked, label)
                } else {
                    egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label)
                }
            });
            if enabled && (response.hovered() || response.has_focus() || response.is_pointer_button_down_on()) {
                ui.painter().rect_filled(rect, 2.0, if response.is_pointer_button_down_on() { tokens.pressed } else { tokens.hover });
            }
            if enabled && response.has_focus() {
                ui.painter().rect_stroke(rect.shrink(1.0), 2.0, egui::Stroke::new(1.0, tokens.focus_ring), egui::StrokeKind::Inside);
            }
            let ink = if enabled { tokens.text_primary } else { tokens.text_secondary };
            if checked == Some(true) {
                let glyph = egui::Rect::from_center_size(egui::pos2(rect.left() + 20.0, rect.center().y), egui::Vec2::splat(16.0));
                paint_ribbon_picker_glyph(ui, glyph, UiIcon::Check, ink);
            }
            let text_rect = egui::Rect::from_min_max(egui::pos2(rect.left() + 38.0, rect.top()), rect.right_bottom());
            ui.painter_at(text_rect).text(
                egui::pos2(text_rect.left(), rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(theme::font::LABEL),
                ink,
            );
            response
        })
        .inner;
    if enabled {
        response
    } else {
        office::disabled_tip(response, &i18n::tf("Add a command (maximum {count})", &[("count", &state::MAX_QAT.to_string())]))
    }
}

fn render_qat_quick_menu(document: &DocumentWindow, ui: &mut Ui, frame: &mut QatQuickFrame) {
    let tokens = theme::tokens(ui);
    let label = i18n::t("Customize Quick Access Toolbar");
    let response = ui
        .push_id(("qat-quick-trigger", &document.session_id), |ui| {
            let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 30.0), egui::Sense::click());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
            if frame.popup_before || response.hovered() || response.is_pointer_button_down_on() {
                ui.painter().rect_filled(rect, 2.0, if response.is_pointer_button_down_on() { tokens.pressed } else { tokens.hover });
            }
            if frame.popup_before || response.has_focus() || response.hovered() {
                let ink = if response.has_focus() { tokens.focus_ring } else { tokens.ribbon_inline_edge };
                ui.painter().rect_stroke(rect.shrink(1.0), 2.0, egui::Stroke::new(1.0, ink), egui::StrokeKind::Inside);
            }
            paint_ribbon_picker_glyph(
                ui,
                egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(12.0)),
                UiIcon::ChevronDown,
                tokens.text_primary,
            );
            response
        })
        .inner;
    frame.trigger_hit =
        ui.input(|input| input.pointer.press_origin().or(input.pointer.interact_pos()).is_some_and(|pos| response.rect.contains(pos)));
    let live = !pho_ui::runtime::measure::active(ui.ctx()) && !ui.is_sizing_pass() && ui.clip_rect().contains_rect(response.rect);
    frame.observe_primary(document, &response, live);
    let was_open = frame.popup_before && !frame.dismissal;
    let activated = live && !frame.dismissal && frame.accept(&response);
    if activated && !was_open {
        frame.route.epoch = frame.route.epoch.wrapping_add(1);
    }
    let mut rows = Vec::new();
    let mut popup_rect = None;
    let current = document.qat_commands();
    if frame.dismissal || activated && was_open {
        ScopedPrimaryRelease::retire(ui.ctx(), frame.id);
        egui::Popup::close_id(ui.ctx(), response.id.with("popup"));
        if frame.escape || activated {
            response.request_focus();
        }
    } else if live {
        let font = egui::FontId::proportional(theme::font::LABEL);
        let measure = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), font.clone(), tokens.text_primary).size().x;
        let longest = QAT_QUICK_COMMANDS
            .iter()
            .map(|command| measure(i18n::t(command_spec(*command).label)))
            .fold(measure(i18n::t("More Commands...")), f32::max);
        let width = (measure(label) + 28.0).max(longest + 50.0).max(204.0).min((ui.ctx().content_rect().width() - 16.0).max(1.0));
        let shown = egui::Popup::menu(&response)
            .open_memory((activated && !was_open).then_some(egui::SetOpenCommand::Bool(true)))
            .width(width)
            .frame(egui::Frame::new().fill(tokens.raised).stroke(egui::Stroke::new(1.0, tokens.ribbon_inline_edge)).corner_radius(3.0))
            .show(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.allocate_ui_with_layout(egui::vec2(width, 28.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(14.0);
                    ui.label(RichText::new(label).strong().size(theme::font::LABEL).color(tokens.text_primary));
                });
                // Actual prior focus and one actual local navigation receipt;
                // keyboard opens focus the first enabled row. No global trap.
                let enabled_count =
                    QAT_QUICK_COMMANDS.iter().filter(|command| current.contains(command) || current.len() < state::MAX_QAT).count() + 1;
                let old_focus = frame
                    .prior
                    .as_ref()
                    .and_then(|surface| surface.rows.iter().filter(|leaf| leaf.enabled).position(|leaf| Some(leaf.id) == surface.focus));
                let focus_index = if frame.direction != 0 && frame.first_pass && was_open {
                    let dir = frame.direction;
                    ui.input_mut(|input| {
                        if dir < 0 {
                            let _ = input.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab)
                                || input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp);
                        } else {
                            let _ = input.consume_key(egui::Modifiers::NONE, egui::Key::Tab)
                                || input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown);
                        }
                    });
                    ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
                    Some(old_focus.map_or(if dir > 0 { 0 } else { enabled_count - 1 }, |index| {
                        if dir > 0 { (index + 1) % enabled_count } else { (index + enabled_count - 1) % enabled_count }
                    }))
                } else if activated && !matches!(frame.activation, Some(QatQuickActivation::Pointer(_))) {
                    Some(0)
                } else {
                    None
                };
                let mut next_focus = 0;
                ui.push_id(("qat-quick-rows", frame.route.epoch), |ui| {
                    for command in QAT_QUICK_COMMANDS {
                        let checked = current.contains(&command);
                        let enabled = checked || current.len() < state::MAX_QAT;
                        let row = ui
                            .push_id(command as u8, |ui| qat_quick_menu_row(ui, i18n::t(command_spec(command).label), width, Some(checked), enabled))
                            .inner;
                        let choice = QatQuickChoice::Toggle(command, checked);
                        if enabled {
                            if focus_index == Some(next_focus) {
                                row.request_focus();
                            }
                            next_focus += 1;
                            let actual =
                                !pho_ui::runtime::measure::active(ui.ctx()) && !ui.is_sizing_pass() && ui.clip_rect().contains_rect(row.rect);
                            if was_open {
                                frame.observe_primary(document, &row, actual);
                                if actual && frame.accept(&row) {
                                    frame.choice = Some(choice);
                                }
                            }
                        }
                        rows.push(QatQuickLeaf { id: row.id, rect: row.interact_rect, layer: row.layer_id, choice: Some(choice), enabled });
                    }
                    let (divider, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
                    ui.painter().rect_filled(divider, 0.0, tokens.border);
                    let row = ui.push_id("more", |ui| qat_quick_menu_row(ui, i18n::t("More Commands..."), width, None, true)).inner;
                    if focus_index == Some(next_focus) {
                        row.request_focus();
                    }
                    let actual = !pho_ui::runtime::measure::active(ui.ctx()) && !ui.is_sizing_pass() && ui.clip_rect().contains_rect(row.rect);
                    if was_open {
                        frame.observe_primary(document, &row, actual);
                        if actual && frame.accept(&row) {
                            frame.choice = Some(QatQuickChoice::More);
                        }
                    }
                    rows.push(QatQuickLeaf {
                        id: row.id,
                        rect: row.interact_rect,
                        layer: row.layer_id,
                        choice: Some(QatQuickChoice::More),
                        enabled: true,
                    });
                    if frame.choice.is_some() {
                        ui.close();
                    }
                });
            });
        popup_rect = shown.map(|shown| shown.response.interact_rect);
        if frame.choice.is_some() {
            egui::Popup::close_id(ui.ctx(), response.id.with("popup"));
            response.request_focus();
            frame.route.dismissed = true;
        }
    }
    let expanded = live && popup_rect.is_some() && egui::Popup::is_id_open(ui.ctx(), response.id.with("popup"));
    if !expanded && let Some(prior) = &frame.prior {
        // Closing or retiring one actual popup must not leave its old leaf
        // owning a later native key while the background is shown again.
        for leaf in &prior.rows {
            if ui.memory(|memory| memory.has_focus(leaf.id)) {
                ui.memory_mut(|memory| memory.surrender_focus(leaf.id));
            }
        }
    }
    let actual_choice = frame.choice.filter(|choice| {
        frame.prior.as_ref().is_some_and(|prior| {
            prior
                .rows
                .iter()
                .any(|leaf| leaf.enabled && leaf.choice == Some(*choice) && frame.activation.is_some_and(|activation| activation.id() == leaf.id))
        })
    });
    frame.choice = actual_choice;
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_has_popup(egui::accesskit::HasPopup::Menu);
        node.set_expanded(expanded);
    });
    frame.foreground |= activated || expanded || frame.choice.is_some();
    if live {
        let trigger = QatQuickLeaf { id: response.id, rect: response.interact_rect, layer: response.layer_id, choice: None, enabled: true };
        let rows = if expanded { rows } else { Vec::new() };
        let focus = ui.memory(|m| m.focused()).filter(|focus| *focus == trigger.id || rows.iter().any(|leaf| leaf.enabled && leaf.id == *focus));
        frame.route.live = Some(QatQuickSurface {
            trigger,
            rows,
            popup: popup_rect.filter(|_| expanded),
            focus,
            frame: ui.ctx().cumulative_frame_nr(),
            pass: ui.ctx().cumulative_pass_nr(),
        });
    } else {
        frame.retire(ui.ctx());
    }
    let _ = response.on_hover_text(label);
}

fn apply_qat_quick_choice(document: &mut DocumentWindow, choice: QatQuickChoice, ctx: &egui::Context) {
    if !qat_quick_allowed(document, ctx) || document.canvas_primary_active() || !document.command_search_canvas_keys.is_empty() {
        return;
    }
    match choice {
        QatQuickChoice::Toggle(command, checked) => {
            if !QAT_QUICK_COMMANDS.contains(&command) || !command_actionable(command) {
                return;
            }
            let prefs = Arc::clone(&document.prefs);
            let root = document.file_root.clone();
            let mut status = document.status.clone();
            // Revalidate the actual row's checked state and bounded capacity
            // under the existing shared preference lock before persistence.
            update_preferences(&prefs, root.as_deref(), &mut status, |next| {
                if next.qat.contains(&command) != checked {
                    return;
                }
                if checked {
                    let _ = next.remove_qat(command);
                } else {
                    let _ = next.add_qat(command);
                }
            });
            document.status = status;
        }
        QatQuickChoice::More => {
            document.options_page = OptionsPage::Keyboard;
            document.open_options_dialog();
        }
    }
    ctx.request_repaint();
}
