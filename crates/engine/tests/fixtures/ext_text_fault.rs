// Shared synthetic fault seam. The marker is process-local; the separate
// append-only trace records the requested post before a damaged reply.
pub fn inject(base: &str, trace: &std::path::Path, fail_at: usize, fault: &str) -> String {
    let setup = "session_dir = None\n";
    let dispatch = "    message = json.loads(payload)\n";
    let post = "    elif mtype == \"ext_text_input\":\n";
    for needle in [setup, dispatch, post] {
        assert_eq!(base.matches(needle).count(), 1, "exact fixture seam");
    }
    let setup_replacement = format!("{setup}import hashlib\nimport os\nseen_text = 0\nfault_trace = {:?}\n", trace.to_string_lossy());
    let dispatch_replacement = format!(
        r#"{dispatch}    with open(fault_trace, "a", encoding="utf-8") as f:
        if message.get("type") == "open":
            print("open", os.getpid(), hashlib.sha256((session_dir / message["name"]).read_bytes()).hexdigest(), sep="|", file=f)
        else:
            print("request", os.getpid(), message.get("type"), message.get("event", ""), sep="|", file=f)
"#
    );
    let post_replacement = format!(
        r#"{post}        seen_text += 1
        fault = {fault:?} if seen_text == {fail_at} else "exact"
        if fault in ("selection_collapse_unconfirmed", "bad_ext_text_input", "unsupported", "no_document"):
            send({{"type":"error","code":fault,"message":"synthetic predispatch refusal"}})
            continue
        selected_text += "|" + message["event"] + ":" + message["text"]
        with open(fault_trace, "a", encoding="utf-8") as f:
            print("post", os.getpid(), message["event"], message["text"], sep="|", file=f)
        if fault != "exact":
            if fault == "eof":
                break
            if fault == "partial":
                sys.stdout.buffer.write(struct.pack(">I", 100) + b"\x01{{")
                sys.stdout.buffer.flush()
                break
            if fault == "generic":
                reply = {{"type":"accepted","operation":"command"}}
            elif fault == "sibling":
                reply = {{"type":"accepted","operation":"key"}}
            elif fault == "case":
                reply = {{"type":"accepted","operation":"EXT_TEXT_INPUT"}}
            elif fault == "state":
                reply = {{"type":"state","selection":"foreign state","truncated":False}}
            elif fault == "opened":
                reply = {{"type":"document_opened","width_twips":12808,"height_twips":16408,"tile_mode":1}}
            elif fault == "tile":
                reply = {{"type":"tile","width":1,"height":1,"tile_mode":1,"byte_len":4}}
            else:
                raise RuntimeError("unknown synthetic fault")
            send(reply)
            if fault == "tile":
                sys.stdout.buffer.write(struct.pack(">I",5)+b"\x03"+bytes([7])*4)
                sys.stdout.buffer.flush()
            continue
"#
    );
    base.replace(setup, &setup_replacement).replace(dispatch, &dispatch_replacement).replace(post, &post_replacement)
}
