// Root-hosted all-fit Home Ribbon Paste only. An accepted local action may
// request the existing viewport paste operation after the actual Workspace
// and egui pass have finished. No clipboard data, host access, response
// token, queued replay, or authority over other paste routes is stored here.
#[derive(Clone, Copy)]
struct RootRibbonPasteOrigin {
    leaf: Option<ClipboardLeafReceipt>,
    competing_toolbar: bool,
}

#[derive(Clone, Copy)]
struct RootPasteActivation {
    leaf: egui::Id,
    keyboard: Option<egui::Key>,
}

impl RootRibbonPasteOrigin {
    fn activation(
        self,
        ctx: &egui::Context,
        events: &[egui::Event],
        entry_focus: Option<egui::Id>,
        fresh_craft: Option<(egui::Key, ToolbarAction)>,
        prior: &WideClipboardRoute,
    ) -> Option<RootPasteActivation> {
        let leaf = self.leaf.filter(|leaf| leaf.accepted == Some(ToolbarAction::Paste))?;
        let response = ctx.read_response(leaf.id)?;
        if self.competing_toolbar
            || !response.enabled()
            || !response.interact_rect.is_positive()
            || ctx.viewport_id() != egui::ViewportId::ROOT
            || ctx.current_pass_index() != 0
            || pho_ui::runtime::keys::textless_paste(ctx)
            || !ctx.input(|i| i.focused && !i.viewport().close_requested() && i.modifiers == egui::Modifiers::NONE && !i.pointer.any_down())
        {
            return None;
        }
        let held = pho_ui::runtime::keys::held(ctx).into_iter().map(|key| key.to_egui()).collect::<Vec<_>>();
        let keyed = pho_ui::runtime::keys::keyed(ctx);
        // Pointer release, current AT Click, and genuinely focused Enter/Space
        // are distinct existing activation routes. Other raw events/held keys
        // cannot grant a request, even if their competing action has already
        // been consumed by the UI. Craft can consume the actual activation
        // key before the app; its public held/keyed receipt is then required.
        let mut actual = events.iter().filter(|event| !matches!(event, egui::Event::PointerMoved(_)));
        if response.clicked_by(egui::PointerButton::Primary) {
            if !held.is_empty() || keyed {
                return None;
            }
            let release = actual.next().is_some_and(|event| {
                matches!(event, egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers }
                    if *modifiers == egui::Modifiers::NONE && response.interact_rect.contains(*pos))
            });
            return (release && actual.next().is_none()).then_some(RootPasteActivation { leaf: leaf.id, keyboard: None });
        }
        if held.is_empty()
            && !keyed
            && actual.next().is_some_and(|event| {
                matches!(event, egui::Event::AccessKitActionRequest(request)
                    if request.action == egui::accesskit::Action::Click && request.target_node == leaf.id.accesskit_id())
            })
            && actual.next().is_none()
        {
            return Some(RootPasteActivation { leaf: leaf.id, keyboard: None });
        }
        if !leaf.focused_nonpointer || entry_focus != Some(leaf.id) || !ctx.memory(|m| m.has_focus(leaf.id) && m.had_focus_last_frame(leaf.id)) {
            return None;
        }
        let raw_keys = events
            .iter()
            .filter_map(|event| match event {
                egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. }
                    if *modifiers == egui::Modifiers::NONE && matches!(key, egui::Key::Enter | egui::Key::Space) =>
                {
                    Some(*key)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let key = match (raw_keys.as_slice(), held.as_slice()) {
            ([key], []) => *key,
            ([key], [held]) if key == held => *key,
            ([], [key]) if keyed && fresh_craft == Some((*key, ToolbarAction::Paste)) && matches!(key, egui::Key::Enter | egui::Key::Space) => *key,
            _ => return None,
        };
        // Egui may normalize a genuinely repeated physical press to
        // repeat=false after focus moves. A prior held actual generation
        // cannot grant a new local keyboard activation.
        if prior.craft_seen.contains(&key) || prior.root_paste_keys.iter().any(|held| held.key == key && held.live) {
            return None;
        }
        if !events.iter().all(|event| match event {
            egui::Event::PointerMoved(_) => true,
            egui::Event::Key { key: actual, pressed: true, repeat: false, modifiers, .. } => *actual == key && *modifiers == egui::Modifiers::NONE,
            // The single actual Space activation can also carry its normal
            // text event (the existing Clipboard ownership consumes it).
            egui::Event::Text(text) => key == egui::Key::Space && text == " ",
            _ => false,
        }) || events.iter().filter(|event| matches!(event, egui::Event::Text(_))).count() > 1
        {
            return None;
        }
        Some(RootPasteActivation { leaf: leaf.id, keyboard: Some(key) })
    }
}

// Input-only receipt for an exact keyboard activation whose genuine
// root Ribbon focus is moved to Canvas. It cannot authorize any Paste,
// owns no payload, and survives only as a finite Enter/Space key-up
// tombstone if the platform abandons the held physical generation.
#[derive(Clone, Copy)]
struct RootPasteHeldKey {
    key: egui::Key,
    live: bool,
}

#[derive(Default)]
struct RootPasteHeldPass {
    adjacent_space: bool,
}

impl RootPasteHeldPass {
    fn owns(
        &mut self,
        keys: &mut Vec<RootPasteHeldKey>,
        ctx: &egui::Context,
        craft_held: &[egui::Key],
        event: &egui::Event,
        following: &[egui::Event],
    ) -> bool {
        // The only text claim is the one immediate exact companion observed
        // after the same owned raw Space press. No text-only inference.
        let adjacent_space = std::mem::take(&mut self.adjacent_space);
        match event {
            egui::Event::Key { key, pressed: true, repeat, .. } => {
                let Some(index) = keys.iter().position(|held| held.key == *key) else {
                    return false;
                };
                let continuous = keys[index].live
                    && (craft_held.contains(key)
                        || ctx.input(|input| input.key_down(*key))
                        || following.iter().any(|event| matches!(event, egui::Event::Key {key: released, pressed: false, ..} if released == key)));
                if continuous || *repeat {
                    // Actual repeated Enter/Space can have repeat=false
                    // after the focus transfer, but its same physical
                    // generation is still known from the previous pass.
                    self.adjacent_space = *key == egui::Key::Space;
                    true
                } else {
                    // Observed physical disappearance/loss followed by a
                    // fresh nonrepeat press: supersede the orphan tombstone.
                    keys.remove(index);
                    false
                }
            }
            egui::Event::Key { key, pressed: false, .. } => {
                let before = keys.len();
                keys.retain(|held| held.key != *key);
                before != keys.len()
            }
            egui::Event::Text(text) => adjacent_space && text == " ",
            egui::Event::WindowFocused(false) => {
                for held in keys {
                    held.live = false;
                }
                false
            }
            _ => false,
        }
    }

    fn finish(keys: &mut [RootPasteHeldKey], ctx: &egui::Context, craft_held: &[egui::Key]) {
        ctx.input(|input| {
            for held in keys {
                // Never resurrect an abandoned generation just because
                // public held state later reappears. A real fresh press
                // supersedes it; a delayed matching release clears it.
                held.live &= input.focused && (craft_held.contains(&held.key) || input.key_down(held.key));
            }
        });
    }
}

#[derive(Clone, Copy)]
struct RootPasteCanvas {
    id: egui::Id,
    rect: egui::Rect,
    hit: egui::Rect,
    layer: egui::LayerId,
    has_at: bool,
}

impl RootPasteCanvas {
    fn from_response(ctx: &egui::Context, response: &egui::Response, page: egui::Rect) -> Option<Self> {
        (response.enabled() && response.sense.is_focusable() && response.rect.is_positive() && response.interact_rect.intersect(page).is_positive())
            .then(|| Self {
                id: response.id,
                rect: response.rect,
                hit: response.interact_rect,
                layer: response.layer_id,
                has_at: ctx.has_accesskit_node(response.id),
            })
    }

    fn response(self, ctx: &egui::Context) -> Option<egui::Response> {
        ctx.read_response(self.id).filter(|response| {
            response.enabled()
                && response.sense.is_focusable()
                && response.rect == self.rect
                && response.interact_rect == self.hit
                && response.layer_id == self.layer
                && ctx.has_accesskit_node(self.id) == self.has_at
        })
    }

    fn completed(self, ctx: &egui::Context) -> bool {
        ctx.widget_rect_last_pass(self.id).is_some_and(|widget| {
            widget.enabled
                && widget.visible
                && widget.sense.is_focusable()
                && widget.rect == self.rect
                && widget.interact_rect == self.hit
                && widget.layer_id == self.layer
        })
    }
}

struct RootPasteCandidate {
    session: String,
    activation: RootPasteActivation,
    canvas: RootPasteCanvas,
    frame: u64,
    pass: u64,
}

#[derive(Clone, Copy)]
struct RootPasteSeal {
    canvas: RootPasteCanvas,
    frame: u64,
    pass: u64,
}

fn root_paste_key() -> egui::Id {
    egui::Id::unique("pho-docs-root-ribbon-paste-pass-seal")
}

fn root_paste_competing_child_input(ui: &Ui) -> bool {
    let ctx = ui.ctx();
    // These are actual events/physical receipts from the running child
    // viewport, not a prediction of whether it will accept a command. The
    // child still receives and handles exactly its ordinary input.
    ui.input(|input| {
        input.focused
            || input.pointer.any_down()
            || !input.keys_down.is_empty()
            || input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::AccessKitActionRequest(_)
                        | egui::Event::Key { .. }
                        | egui::Event::PointerButton { .. }
                        | egui::Event::Text(_)
                        | egui::Event::Ime(_)
                        | egui::Event::Paste(_)
                        | egui::Event::PasteImage(_)
                        | egui::Event::MiddleClickPaste { .. }
                        | egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Touch { .. }
                        | egui::Event::MouseWheel { .. }
                        | egui::Event::Zoom(_)
                        | egui::Event::Rotate(_)
                        | egui::Event::WindowFocused(_)
                )
            })
    }) || pho_ui::runtime::keys::keyed(ctx)
        || pho_ui::runtime::keys::textless_paste(ctx)
        || !pho_ui::runtime::keys::held(ctx).is_empty()
    // PointerMoved, MouseMoved, PointerGone and idle hosting are not
    // competing actions; they cannot turn off a genuine current root Paste.
}

fn root_paste_document_available(document: &DocumentWindow) -> bool {
    document.viewport_id == egui::ViewportId::ROOT
        && document.active_tab == RibbonTab::Home
        && !document_shortcuts_blocked(document)
        && !canvas_input_blocked(document)
        && !document.text_fallback
        && document.backstage.is_none()
        && !document.focus_mode
        && !document.key_tips
        && !(document.find_open && (document.find_text_focused || document.find_focus_query))
        && command_availability(CommandId::Paste, CommandState::for_document(document)) == Availability::Enabled
}

impl RootPasteCandidate {
    fn seal(self, ctx: &egui::Context, document: &DocumentWindow) {
        if self.session != document.session_id
            || !root_paste_document_available(document)
            || ctx.viewport_id() != egui::ViewportId::ROOT
            || ctx.current_pass_index() != 0
            || ctx.cumulative_frame_nr() != self.frame
            || ctx.cumulative_pass_nr() != self.pass
            || ctx.will_discard()
            || !ctx.input(|input| input.focused && !input.viewport().close_requested())
            || egui::Popup::is_any_open(ctx)
            || ctx.memory(|memory| memory.focused()).is_some_and(|focus| focus != self.activation.leaf && focus != self.canvas.id)
        {
            return;
        }
        let Some(response) = self.canvas.response(ctx) else {
            return;
        };
        if let Some(key) = self.activation.keyboard {
            let route_id = wide_clipboard_input_id(document);
            let egui_down = ctx.input(|input| input.key_down(key));
            let seeded = ctx.data_mut(|data| {
                let Some(mut route) = data.get_temp::<WideClipboardRoute>(route_id) else {
                    return false;
                };
                let actual = route
                    .surface
                    .as_ref()
                    .and_then(|surface| surface.activated_leaf)
                    .is_some_and(|leaf| leaf.id == self.activation.leaf && leaf.accepted == Some(ToolbarAction::Paste));
                if !actual || !(route.craft_seen.contains(&key) || (egui_down && route.keys.contains(&key))) {
                    return false;
                }
                route.root_paste_keys.retain(|held| held.key != key);
                route.root_paste_keys.push(RootPasteHeldKey { key, live: true });
                data.insert_temp(route_id, route);
                true
            });
            if !seeded {
                return;
            }
        }
        // The current real root Canvas should receive the existing runtime's
        // focus registration before Craft finishes this pass. A later discard
        // can cancel the request, not the input ownership of that moved focus.
        response.request_focus();
        ctx.data_mut(|data| data.insert_temp(root_paste_key(), RootPasteSeal { canvas: self.canvas, frame: self.frame, pass: self.pass }));
    }
}

// Local output-only boundary installed after the existing Craft runtime.
// The sealed receipt exists for this pass only. A discard (even when the
// maximum prevents another pass), focus loss, missing real Canvas, or any
// competing output drops it. Nothing is replayed into a subsequent frame.
pub(crate) struct RootRibbonPasteBoundary;

impl egui::Plugin for RootRibbonPasteBoundary {
    fn debug_name(&self) -> &'static str {
        "pho-docs-root-ribbon-paste-output"
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        let Some(seal) = ctx.data(|data| data.get_temp::<RootPasteSeal>(root_paste_key())) else {
            return;
        };
        let root = egui::ViewportId::ROOT;
        let pass = ctx.cumulative_pass_nr_for(root);
        let frame = ctx.cumulative_frame_nr_for(root);
        // An immediate child output may have popped to parent memory, but
        // the ROOT pass has not completed yet. Never consume or authorize
        // based on that apparent current viewport alone.
        if pass == seal.pass && frame == seal.frame {
            return;
        }
        ctx.data_mut(|data| data.remove::<RootPasteSeal>(root_paste_key()));
        if seal.pass.checked_add(1) != Some(pass)
            || frame != seal.frame
            || ctx.viewport_id() != root
            || output.platform_output.requested_discard()
            || output.platform_output.num_completed_passes != 1
            || !ctx.input(|input| input.focused && !input.viewport().close_requested())
            || !ctx.memory(|memory| memory.has_focus(seal.canvas.id))
            || !seal.canvas.completed(ctx)
            || !output.platform_output.commands.is_empty()
            || output.platform_output.accesskit_update.as_ref().map(|tree| tree.focus) != seal.canvas.has_at.then(|| seal.canvas.id.accesskit_id())
            || output.viewport_output.values().any(|viewport| {
                viewport.commands.iter().any(|command| {
                    !matches!(
                        command,
                        egui::ViewportCommand::Title(_)
                            | egui::ViewportCommand::IMERect(_)
                            | egui::ViewportCommand::IMEAllowed(_)
                            | egui::ViewportCommand::IMEPurpose(_)
                    )
                })
            })
        {
            return;
        }
        if let Some(viewport) = output.viewport_output.get_mut(&root)
            && viewport.parent == root
            && viewport.class == egui::ViewportClass::Root
        {
            viewport.commands.push(egui::ViewportCommand::RequestPaste);
        }
    }
}
