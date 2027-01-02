#!/usr/bin/env python3
"""Pinned Writer view-mode semantic fixture; not a general ODF parser."""
from pathlib import Path
import hashlib
import json
import struct
import zipfile
import xml.etree.ElementTree as E
D="{urn:oasis:names:tc:opendocument:xmlns:drawing:1.0}"
T="{urn:oasis:names:tc:opendocument:xmlns:text:1.0}"
O="{urn:oasis:names:tc:opendocument:xmlns:office:1.0}"
S="{urn:oasis:names:tc:opendocument:xmlns:style:1.0}"
X="{http://www.w3.org/1999/xlink}"
SVG="{urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0}"

def sha(data): return hashlib.sha256(data).hexdigest()
def local(k):return k.split("}")[-1]
def snap(path, png):
    with zipfile.ZipFile(path) as z:
        assert z.testzip() is None
        doc=E.fromstring(z.read("content.xml"));styles=E.fromstring(z.read("styles.xml"))
        body=doc.find(O+"body/"+O+"text");assert body is not None
        paragraphs=[(local(n.tag),"".join(n.itertext())) for n in body.iter() if n.tag in (T+"p",T+"h")]
        frames=list(body.iter(D+"frame")); images=list(body.iter(D+"image"))
        assert len(frames)==len(images)
        if not frames: return {"paragraphs":paragraphs,"frames":[]}
        assert len(frames)==1
        f=frames[0]; image=f.find(D+"image");assert image is not None
        media=z.read(image.get(X+"href"));assert media==png
        attrs={local(k):v for k,v in f.attrib.items() if k!=D+"style-name"}
        props={}
        name=f.get(D+"style-name");seen=set()
        allstyles={n.get(S+"name"):n for r in (styles,doc) for n in r.iter(S+"style") if n.get(S+"family")=="graphic"}
        while name:
            assert name not in seen and name in allstyles
            seen.add(name);n=allstyles[name];p=n.find(S+"graphic-properties")
            if p is not None:
                for k,v in p.attrib.items():props.setdefault(local(k),v)
            name=n.get(S+"parent-style-name")
        parent={c:n for n in body.iter() for c in n};anchor=parent[f]
        ps=[n for n in body.iter() if n.tag in (T+"p",T+"h")]
        assert anchor in ps
        return {"paragraphs":paragraphs,"frames":[{"attrs":attrs,"style_graphic_props":props,"anchor_paragraph":ps.index(anchor),"anchor_child_index":list(anchor).index(f),"media_sha":sha(media)}]}
def difference(a,b):
    if a==b:return {}
    return {"before":a,"after":b}


def request(bridge, msg, expected=None):
    reply, events, data=bridge.request(msg)
    if expected is not None:
        assert reply["type"]==expected,(msg,reply)
    return reply,events,data

def read_only(bridge, enabled):
    reply, _, _ = request(bridge, {"type":"set_view_read_only","enabled":enabled})
    assert reply["type"]=="view_read_only_set" and reply["enabled"] is enabled, reply
    assert type(reply["view_id"]) is int and reply["view_id"] >= 0, reply
    return reply["view_id"]

def reject_invalid_modes(bridge):
    # Only the new typed request is exact; existing flat parser semantics are
    # unchanged. These ordinary schema errors must refuse before invoking LOK.
    for msg in ({"type":"set_view_read_only","enabled":1},
                {"type":"set_view_read_only","enabled":"true"},
                {"type":"set_view_read_only","enabled":True,"view_id":0}):
        reply,_,_=request(bridge,msg)
        assert reply.get("type")=="error" and reply.get("code")=="view_mode_bad_request",reply
    payload=b'{"type":"set_view_read_only","enabled":true,"enabled":false}'
    bridge.proc.stdin.write(struct.pack(">I",len(payload)+1)+b"\x01"+payload)
    bridge.proc.stdin.flush()
    kind,body=bridge.read_frame();reply=json.loads(body)
    assert kind==1 and reply.get("type")=="error" and reply.get("code")=="view_mode_bad_request",reply

def mouse(bridge,event,x,y):
    return request(bridge,{"type":"mouse","event":event,"x":x,"y":y,"count":1,"button":0,"modifiers":0},"accepted")[1]

def paint(bridge, dims):
    w,h=dims
    reply,events,pixels=request(bridge,{"type":"paint_tile","width":w,"height":h,"x_twips":0,"y_twips":0},"tile")
    assert len(pixels)==w*h*4
    return events,pixels

def point(bridge,dims):
    events,pixels=paint(bridge,dims)
    w,h=dims
    pts=[(i//4%w,i//4//w) for i in range(0,len(pixels),4) if pixels[i]>=240 and pixels[i+1]<=20 and pixels[i+2]>=240 and pixels[i+3]>=220]
    assert len(pts)>1000
    return ((min(p[0] for p in pts)+max(p[0] for p in pts))*15//2,(min(p[1] for p in pts)+max(p[1] for p in pts))*15//2),events

def settle(bridge,dims):
    events,_=paint(bridge,dims)
    reply,more,_=request(bridge,{"type":"state"},"state")
    return reply,events+more

def graphic_events(events):
    receipts=[e.get("payload","") for e in events if e.get("kind")=="LOK_CALLBACK_GRAPHIC_SELECTION"]
    out=[]
    for receipt in receipts:
        if receipt=="EMPTY" or not receipt: out.append("EMPTY"); continue
        try:
            parts=receipt.split(",",5)
            obj=json.loads(parts[5]); out.append({"rect":list(map(int,parts[:4])),"id":obj.get("id"),"writer":obj.get("isWriterGraphic")})
        except (ValueError,IndexError): out.append("unrecognized")
    return out

def click(bridge,dims,pt):
    x,y=pt
    events=mouse(bridge,"button_down",x,y)+mouse(bridge,"move",x,y)+mouse(bridge,"button_up",x,y)
    state,more=settle(bridge,dims)
    return state,graphic_events(events+more)

def drag(bridge,dims,pt,split):
    x,y=pt
    events=mouse(bridge,"button_down",x,y)+mouse(bridge,"move",x,y)
    if split:
        _,more=settle(bridge,dims);events+=more
    events+=mouse(bridge,"move",x+450,y+225)
    if split:
        _,more=settle(bridge,dims);events+=more
    events+=mouse(bridge,"move",x+1200,y+600)+mouse(bridge,"button_up",x+1200,y+600)
    state,more=settle(bridge,dims)
    return state,graphic_events(events+more)

def save(bridge,case,name):
    receipt,_,_=request(bridge,{"type":"save","name":name,"format":"odt"},"saved")
    result=case/name
    assert receipt["name"]==name and receipt["format"]=="odt" and receipt["bytes"]==result.stat().st_size
    return result

def placement(path, png):
    a=snap(path, png)
    if not a["frames"]:return a
    f=a["frames"][0]
    props={k:v for k,v in f["style_graphic_props"].items() if k in ("horizontal-pos","horizontal-rel","vertical-pos","vertical-rel","x","y")}
    attrs={k:v for k,v in f["attrs"].items() if k in ("x","y","width","height","anchor-type","transform","z-index")}
    return {"paragraphs":a["paragraphs"],"attrs":attrs,"props":props,"anchor":[f["anchor_paragraph"],f["anchor_child_index"]],"media":f["media_sha"]}

def run_native_read_mode_test(Bridge, bridge_bin, lo_program, tmp):
    fixture=tmp/"graphic-selection-session"
    graphic=fixture/"graphic.odt"
    text=fixture/"source.odt"
    png=(fixture/"image-1.png").read_bytes()
    root=tmp/"native-read-mode"
    root.mkdir()
    original_graphic=graphic.read_bytes()
    original_text=text.read_bytes()
    base=placement(graphic,png)
    for mode in ("selected-before-burst","selected-inside-split","unselected-burst","unselected-split","text-selection"):
        case=root/mode
        case.mkdir()
        src=case/"source.odt"
        src.write_bytes(original_text if mode=="text-selection" else original_graphic)
        bridge=Bridge(bridge_bin,lo_program,case,case/"profile")
        try:
            request(bridge,{"type":"hello","protocol":1,"client":"private-view-readonly"},"hello")
            unavailable,_,_=request(bridge,{"type":"set_view_read_only","enabled":True})
            assert unavailable.get("code")=="view_mode_unavailable"
            opened,_,_=request(bridge,{"type":"open","name":src.name},"document_opened")
            reject_invalid_modes(bridge)
            dims=(min((opened["width_twips"]+14)//15,1024),min((opened["height_twips"]+14)//15,1024))
            if mode=="text-selection":
                view=read_only(bridge,True)
                _,pixels=paint(bridge,dims)
                w,h=dims
                rows={}
                for i in range(0,len(pixels),4):
                    x=i//4%w;y=i//4//w
                    if x>=45 and y>=45 and max(pixels[i:i+3])<=80 and pixels[i+3]>=220: rows.setdefault(y,[]).append(x)
                first=next(y for y in sorted(rows) if len(rows[y])>=5);last=first;xs=[]
                for y in sorted(rows):
                    if y<first: continue
                    if y>last+2 or y>first+40:break
                    xs+=rows[y];last=y
                assert max(xs)>min(xs)+20
                x0=(min(xs)-3)*15;x1=(max(xs)+4)*15;y=(first+last)*15//2
                mouse(bridge,"button_down",x0,y);mouse(bridge,"move",x0,y);mouse(bridge,"move",(x0+x1)//2,y);mouse(bridge,"move",x1,y);mouse(bridge,"button_up",x1,y)
                state,_=settle(bridge,dims)
                result=save(bridge,case,"read-output.odt")
                assert snap(result,png)["paragraphs"]==snap(text,png)["paragraphs"] and snap(result,png)["frames"]==[]
                assert state.get("selection")=="PHO Docs P0 sample" and state.get("truncated") is False, state
                print("READ_MODE_TEXT_SELECTION",json.dumps({"selection":state.get("selection"),"truncated":state.get("truncated"),"source_unchanged":src.read_bytes()==original_text},ensure_ascii=False),flush=True)
                assert read_only(bridge,False)==view
            else:
                pt,_=point(bridge,dims)
                if mode=="selected-before-burst":
                    state,receipts=click(bridge,dims,pt)
                    assert any(isinstance(r,dict) and r["writer"] is True for r in receipts) and state.get("selection")==""
                view=read_only(bridge,True)
                if mode=="selected-inside-split":
                    state,receipts=click(bridge,dims,pt)
                    assert any(isinstance(r,dict) and r["writer"] is True for r in receipts) and state.get("selection")==""
                    print("READ_MODE_NATIVE_SELECT",json.dumps(receipts),flush=True)
                state,receipts=drag(bridge,dims,pt,mode.endswith("split"))
                result=save(bridge,case,"read-output.odt")
                observed=placement(result,png)
                assert observed["paragraphs"]==base["paragraphs"] and observed["media"]==base["media"]
                assert observed==base, (mode,base,observed)
                print("READ_MODE_NATIVE_DRAG",json.dumps({"mode":mode,"geometry_or_anchor_changed":observed!=base,"receipts":receipts,"selection":state.get("selection"),"source_unchanged":src.read_bytes()==original_graphic},sort_keys=True),flush=True)
                assert read_only(bridge,False)==view
                pt,_=point(bridge,dims)
                state,receipts=click(bridge,dims,pt)
                assert any(isinstance(r,dict) and r["writer"] is True for r in receipts) and state.get("selection")==""
                _,receipts=drag(bridge,dims,pt,True)
                edited=save(bridge,case,"edit-output.odt")
                after=placement(edited,png)
                assert after["paragraphs"]==base["paragraphs"] and after["media"]==base["media"]
                assert after!=observed, (mode,after,observed)
                print("READ_MODE_EDIT_RESTORED",json.dumps({"mode":mode,"geometry_or_anchor_changed":after!=observed,"receipts":receipts},sort_keys=True),flush=True)
            bridge.shutdown()
        finally:
            bridge.close()
        assert src.read_bytes()==(original_text if mode=="text-selection" else original_graphic)
    assert graphic.read_bytes()==original_graphic and text.read_bytes()==original_text
    print("NATIVE READ MODE PASS: four selected/unselected drag cases, true text selection and editable restoration",flush=True)
