#!/usr/bin/env python3
"""The doctor's message gallery: every message from en.toml, laid out as the doctor shows it.
Usage (from the repo): python3 tools/doctor-gallery.py crates/gui/i18n/en.toml $(git rev-parse --short HEAD) docs/gui/doctor-messages.html
The cards (level, when, helpers) are written here by hand from crates/doctor/src/rules.rs and problem.rs: a new
problem needs a line here. The notes too: drop them once handled."""
import html, json, re, sys


def load_toml(path):
    """The subset en.toml uses: [sections], dotted keys, "strings" and {{ one = "", other = "" }} tables."""
    root, cur = {}, None
    for raw in open(path, encoding="utf-8"):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("["):
            cur = root.setdefault(line.strip("[]"), {})
            continue
        key, _, val = line.partition("=")
        val = val.strip()
        if val.startswith("{"):
            val = {k: json.loads(v) for k, v in re.findall(r'(\w+)\s*=\s*("(?:[^"\\]|\\.)*")', val)}
        else:
            val = json.loads(val)
        node, parts = cur, key.strip().split(".")
        for part in parts[:-1]:
            node = node.setdefault(part, {})
        node[parts[-1]] = val
    return root


en = load_toml(sys.argv[1])
COMMIT, OUT = sys.argv[2], sys.argv[3]
APP = "SideStick"
SAMPLE = {"app": APP, "device": "VPC Throttle", "devices": "VPC Stick and VPC Throttle", "product": "VPC Throttle",
          "vjoy": "2", "who": "Joystick Gremlin", "dll": "2.2.2", "driver": "2.1.9", "n": "3",
          "list": "the axes Rx and Slider, 40 buttons", "program": "VPC Software", "game": "Star Citizen",
          "what": "vJoy", "summary": "2 things to fix · 1 note", "a": "2 things to fix", "b": "1 note",
          "mode": "Landing", "name": "Soft", "place": "VPC Stick · X", "why": "…", "input": "X", "zone": "Flaps down",
          "hz": "100", "axis": "the Y axis", "times": "2.4", "s": "1.6", "group": "vJoy", "at": "2026-11-25 21:40", "ms": "12"}
used = set()


def get(key, count=None):
    node = en
    for part in key.split("."):
        node = node[part]
    used.add(key)
    if isinstance(node, dict):
        node = node["one" if count == 1 else "other"]
    return node


def fill(text, n=None):
    """The placeholders shown with a sample value, marked."""
    out = html.escape(text)
    return re.sub(r"\{(\w+)\}", lambda m: f'<span class="ph" title="{{{m[1]}}}">{html.escape(str(n) if m[1] == "n" and n is not None else SAMPLE.get(m[1], m[1]))}</span>', out)


def w(key, count=None):
    return fill(get(key, count), count)


SIGN_JS = r"""
const INK = "#1f1e1c";
const COL = {red:"#ff2d2d",orange:"#ff9500",yellow:"#e6c84a",blue:"#2f8bff",gray:"#b4b2a9",green:"#22c55e"};
function sign(level, size) {
  const c = COL[level], w = 2.6;
  const line = d => `<path d="${d}" fill="none" stroke="${INK}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;
  const base = level === "orange"
    ? `<path d="M12 2.2 L22.6 20.6 Q23.2 21.8 21.8 21.8 L2.2 21.8 Q0.8 21.8 1.4 20.6 Z" fill="${c}" stroke="${c}" stroke-width="1.5" stroke-linejoin="round"/>`
    : `<circle cx="12" cy="12" r="11" fill="${c}"/>`;
  const mark = {
    red: line("M8 8 L16 16 M16 8 L8 16"),
    orange: line("M12 9 L12 14.5") + `<circle cx="12" cy="18" r="1.5" fill="${INK}"/>`,
    yellow: line("M6.5 12 L16.5 12 M12.5 7.5 L17 12 L12.5 16.5"),
    blue: `<circle cx="12" cy="12" r="3.6" fill="${INK}"/>`,
    gray: line("M12 11 L12 17") + `<circle cx="12" cy="7.4" r="1.5" fill="${INK}"/>`,
    green: line("M7 12.5 L10.5 16 L17 8.5"),
  }[level];
  return `<svg width="${size}" height="${size}" viewBox="0 0 24 24" style="flex:none">${base}${mark}</svg>`;
}
document.querySelectorAll("[data-sign]").forEach(e => e.innerHTML = sign(e.dataset.sign, +(e.dataset.size || 17)));
"""

HELPER = {"vjoy_control": "doctor.helper.vjoy_control", "turn_vjoy_on": "doctor.helper.turn_vjoy_on",
          "hidhide": "doctor.helper.hidhide", "copy": "doctor.helper.copy_and_hidhide",
          "crash_file": "doctor.helper.crash_file", "got_it": "doctor.helper.got_it",
          "not_needed": "doctor.helper.not_needed", "calibrate": "doctor.helper.calibrate",
          "set_up": "doctor.helper.set_up", "no_thanks": "doctor.helper.no_thanks",
          "share": "doctor.helper.share_led", "report": "doctor.helper.send_report"}
# Hidden today (doctor_words::shown): their flow comes later.
HIDDEN = {"guide": "the guide", "checkup": "run the checkup (its row's Run)"}

# One entry per card: group, (level, when), key or (title, detail) keys, helpers, a note.
# Taken from crates/doctor/src/rules.rs, checkup.rs, problem.rs (helpers) and crates/gui/src/wording.rs at COMMIT.
NOTES = []


def note(text):
    NOTES.append(text)
    return len(NOTES)


VOICE = note("<b>Who speaks</b>: the doctor's cards say {app} for the program (DESIGN.md \"Who speaks\"), but some "
             "[setup] words still say \"we\" / \"us\" (\"LEDs unknown to us\", \"Sending us a report\"): for the "
             "wording pass.")
GROUP_NOTES = {}

CARDS = {
 "vjoy": [
  ([("red", "a vJoy change runs (our vJoy control, Turn vJoy on)")], "vjoy_changing", [], None),
  ([("red", "vJoy not installed")], "vjoy_missing", ["guide"], None),
  ([("red", "vJoy didn't answer within 10 s at the launch")], "vjoy_no_answer", [], None),
  ([("red", "the driver installed but disabled")], "vjoy_disabled", ["turn_vjoy_on", "guide"], None),
  ([("red", "the DLL and the driver differ")], "vjoy_mismatch", ["guide"], None),
  ([("orange", "the old vJoy, 2.1.9 or older")], "vjoy_legacy", ["guide"], None),
  ([("red", "a vJoy device the profile uses is held, its holder named"), ("red", "its holder unknown"),
    ("yellow", "one the profile doesn't use")],
   ("vjoy_held.title", "vjoy_held.detail", "vjoy_held.unknown", "vjoy_held.unused"), [], None),
  ([("red", "a vJoy device the profile drives isn't there")], "vjoy_device_missing", ["vjoy_control", "guide"], None),
  ([("red", "a vJoy device too small for the profile")], "vjoy_too_small", ["vjoy_control", "guide"], None),
 ],
 "hidhide": [
  ([("orange", "HidHide not installed")], "hidhide_missing", ["guide"], None),
  ([("orange", "installed, its driver not loaded")], "hidhide_stopped", ["guide"], None),
  ([("orange", "HidHide didn't answer within 10 s at the launch")], "hidhide_no_answer", [], None),
  ([("red", "it hides a device we use from us"), ("orange", "not yet in the way")],
   ("not_whitelisted.title", "not_whitelisted.blocking", "not_whitelisted.later"), ["copy", "guide"], None),
  ([("red", "HidHide's window open, not whitelisted, in the way"), ("orange", "not in the way yet")], "hidhide_still_open", [], None),
  ([("red", "HidHide unreadable, a used device hidden from us")], "hidden_from_us", ["copy", "guide"], None),
  ([("orange", "a device online but not hidden from games")], "not_hidden", ["hidhide", "guide"], None),
  ([("orange", "HidHide off, devices online")], ("hidhide_off.title", "hidhide_off.detail#3"), ["hidhide", "guide"], None),
  ([("gray", "HidHide's settings unreadable")], "hidhide_unreadable", ["hidhide"], None),
  ([("gray", "HidHide's window open")], "hidhide_busy", [], None),
 ],
 "devices": [
  ([("red", "the listing didn't come within 15 s")], "devices_unlisted", [], None),
  ([("orange", "the listing came but reading the devices' details hung")], "devices_no_answer", [], None),
  ([("orange", "devices plugged in but hidden from us by HidHide")],
   ("devices_out_of_sight.title#2", "devices_out_of_sight.detail#2"), [], None),
  ([("gray", "just whitelisted, the devices on their way")], "devices_arriving", [], None),
  ([("red", "a required device missing"), ("orange", "an optional one, or one gone a moment ago")],
   ("device_offline.title", "device_offline.detail", "device_offline.optional"), ["not_needed", "guide"], None),
  ([("orange", "a device dropped out 3 times this session")], "dropouts", ["got_it"], None),
  ([("red", "identical devices driving something required"), ("orange", "the others"), ("orange", "with LEDs")],
   ("identical.title", "identical.detail", "identical.detail", "identical.no_leds"), [], None),
  ([("yellow", "devices whose axes aren't calibrated")], ("axes_to_calibrate.title#2", "axes_to_calibrate.detail#2"), ["calibrate"], None),
 ],
 "leds": [
  ([("yellow", "devices whose LEDs aren't placed")], ("leds_to_set_up.title#2", "leds_to_set_up.detail#2"), ["set_up"], None),
  ([("gray", "a standard (LampArray) LED device")], "led_standard", [], None),
  ([("orange", "an LED device we don't know"), ("gray", "once answered")],
   ("led_unknown.title", "led_unknown.detail", "led_unknown.asked"), ["no_thanks", "share"], None),
  ([("orange", "a vendor's LED tool running")], "led_vendor_tool", ["guide"], None),
 ],
 "administrator": [
  ([("orange", "our app runs as administrator")], "app_elevated", ["guide"], None),
  ([("orange", "the game runs as administrator"), ("orange", "it may (Windows didn't say)")],
   ("game_elevated.title", "game_elevated.sure", "game_elevated.maybe"), ["guide"], None),
 ],
 "last_session": [
  ([("orange", "the last session crashed, a cause unknown (a known one says its cause)")],
   ("last_session.crashed", "last_session.unknown"), ["crash_file", "report", "got_it"], None),
  ([("orange", "it crashed more than once")], ("last_session.crashed", "last_session.more#3"),
   ["crash_file", "report", "got_it"], None),
  ([("orange", "it switched off by itself (the detail is its cause: vJoy stopped answering…)")],
   ("last_session.stopped", "last_session.unknown"), ["report", "got_it"], None),
  ([("gray", "it didn't end normally (no crash file, no end line)")],
   ("last_session.ended_badly", "last_session.ended_badly_detail"), [], None),
 ],
 "checkup": [
  ([("gray", "never run")], "checkup_not_run", ["checkup"], None),
  ([("gray", "put off with Later")], "checkup_later", ["checkup"], None),
  ([("yellow", "a device reports below 125 Hz (125 itself is fine)")], "slow_reports", [], None),
  ([("gray", "a device sent nothing in the 3 s hands off")], "not_signaling", [], None),
  ([("yellow", "an axis noisier than at its calibration")], "noisier", [], None),
  ([("orange", "vJoy written but not read back")], "vjoy_no_read_back", [], None),
  ([("gray", "Windows took over 1 s to list or open the devices")], "slow_device_list", [], None),
 ],
}
OK = {"vjoy": [("doctor.ok.vjoy", 3)], "hidhide": [("doctor.ok.hidhide", None)],
      "devices": [("doctor.ok.devices", 4), ("doctor.ok.no_devices", None)],
      "leds": [("doctor.ok.leds", None)], "administrator": [("doctor.ok.administrator", None)],
      "last_session": [("doctor.ok.last_session", None)], "checkup": [("doctor.ok.checkup", None)]}



def keyed(spec, i):
    """A key of an entry, '#n' picking the count for a plural."""
    key, _, n = spec.partition("#")
    return w("setup." + key, int(n) if n else None), "setup." + key


def card(levels, spec, helpers, n):
    if isinstance(spec, str):
        specs = [spec + ".title", spec + ".detail"]
    else:
        specs = list(spec)
    title, tkey = keyed(specs[0], 0)
    details = [keyed(s, i) for i, s in enumerate(specs[1:])]
    out = []
    for i, (level, when) in enumerate(levels):
        d, dkey = details[min(i, len(details) - 1)]
        shown = [h for h in helpers if h in HELPER]
        hidden = [h for h in helpers if h in HIDDEN]
        btns = "".join(f'<span class="btn">{w(HELPER[h])}</span>' for h in shown)
        btns += "".join(f'<span class="btn hid" title="hidden until built">{HIDDEN[h]}</span>' for h in hidden)
        if not shown:
            btns += '<span class="nobtn">no button today</span>'
        flag = f'<a class="flag" href="#n{n}">{n}</a>' if n and i == 0 else ""
        out.append(f'''<div class="card">
  <div class="when"><span data-sign="{level}" data-size="14"></span>{html.escape(when)}{flag}</div>
  <div class="title" style="color:var(--{level})">{title}</div>
  <div class="detail">{d}</div>
  <div class="btns">{btns}</div>
  <div class="key">{tkey} · {dkey}</div>
</div>''')
    return "\n".join(out)


body = []
for g, cards in CARDS.items():
    name = w("doctor.group." + g)
    oks = " · ".join(w(k, c) for k, c in OK[g])
    gflag = f'<a class="flag" href="#n{GROUP_NOTES[g]}">{GROUP_NOTES[g]}</a>' if g in GROUP_NOTES else ""
    body.append(f'''<section><div class="row"><span data-sign="green" data-size="20"></span><b>{name}</b>
  <span class="faint">when fine: {oks}</span>{gflag}</div>
<div class="cards">{"".join(card(*c) for c in cards)}</div></section>''')


def exists(key):
    node = en
    for part in key.split("."):
        if not isinstance(node, dict) or part not in node:
            return False
        node = node[part]
    return True


def table(title, keys, intro=""):
    gone = [k for k, _ in keys if not exists(k)]
    if gone:
        print("not in en.toml any more:", ", ".join(gone), file=sys.stderr)
    keys = [(k, c) for k, c in keys if exists(k)]
    rows = "".join(f'<tr><td class="k">{k}</td><td>{w(k, c)}</td></tr>' for k, c in keys)
    return f'<h2>{title}</h2>{intro}<table class="words">{rows}</table>'


around = table("The window around them", [(k, c) for k, c in [
    ("doctor.all_good", None), ("doctor.to_fix", 2), ("doctor.notes", 1), ("doctor.more", None), ("doctor.waits", None),
    ("doctor.vjoy_change", None), ("doctor.fix", None), ("doctor.review", None), ("doctor.see", None), ("doctor.run", None),
    ("doctor.run_later", None), ("doctor.done", None), ("doctor.checks_by_itself", None), ("doctor.icon_hint", None),
    ("doctor.icon_hint_on", None), ("doctor.first_run.welcome", None), ("doctor.first_run.close_for_now", None),
    ("doctor.first_run.close_hint", None), ("doctor.first_run.continue", None), ("doctor.startup.button", None),
    ("doctor.startup.off_start", None), ("doctor.startup.on_start", None), ("doctor.startup.tray_start", None),
    ("doctor.startup.and_hides", None), ("doctor.startup.start_on", None), ("doctor.startup.start_in_tray", None),
    ("doctor.startup.tray", None), ("doctor.startup.later", None), ("doctor.footer.signals", None),
    ("doctor.footer.signals_hint", None), ("doctor.pretend_fixed", None), ("doctor.this_session", None),
    ("doctor.and_then", None), ("doctor.helper.later", None), ("doctor.helper.turning_vjoy_on", None)]])
checkup = table("The checkup's dialog", [(f"checkup.{k}", None) for k, v in en.get("checkup", {}).items()
                                          if not isinstance(v, dict)])
turn_on = table("Turn vJoy on", [(f"doctor.turn_vjoy_on.{k}", None) for k in en["doctor"].get("turn_vjoy_on", {})])
report = table("Send a report", [(f"report.{k}", None) for k, v in en.get("report", {}).items()
                                 if not isinstance(v, dict)])
toasts = table("As a toast and in the footer", [("setup.fixed", None), ("status.setup_ok", None),
                ("status.setup_attention", None), ("status.setup_broken", None)],
               '<p class="muted">A card found, worse or better comes as a toast with the card\'s own title and detail. '
               'Once fixed, <code>setup.fixed</code> names its group, the old title struck through.</p>')
waiter = table("The launch's waiter", [(f"waiter.{k}", 2 if k == "profile_problems" else None) for k in
               ["spooling", "ready", "needs_fix", "looking", "profile", "no_profile", "profile_problems", "click",
                "slow.devices", "slow.vjoy", "slow.hidhide", "slow.profile", "slow.leds", "slow.administrator",
                "slow.last_session"]])
go = table("Switch on (go / no-go)", [(f"go.{k}", 2 if k in ("gone_inputs", "gone_read_by_conditions", "led_groups_gone",
           "alone_linked", "unmapped", "not_used") else None) for k in en["go"]])

unused = sorted(k for k in (f"setup.{a}.{b}" if isinstance(v, dict) else f"setup.{a}"
                for a, v in en["setup"].items() for b in (v if isinstance(v, dict) else [None]))
                if k.replace(".None", "") not in used and not k.endswith((".one", ".other")))
unused = [u.replace(".None", "") for u in unused]
# Parts of a sentence built in code (the too-small list, its "someone"): shown inside another one.
unused = [u for u in unused if u not in ("setup.vjoy_too_small.axes", "setup.vjoy_too_small.buttons",
                                          "setup.vjoy_too_small.hats", "setup.vjoy_held.someone")]

notes_html = "".join(f'<li id="n{i}">{t}</li>' for i, t in enumerate(NOTES, 1))
page = f'''<!doctype html>
<!-- The doctor's message gallery: every message of the doctor, Switch on and the
     waiter, from crates/gui/i18n/en.toml at {COMMIT}, laid out by group with its level, when it shows and its buttons.
     A snapshot: en.toml wins once it changes. -->
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Doctor messages</title>
<style>
:root {{ --bg:#1f1e1c; --panel:#262523; --card:#2c2c2a; --text:#f1efe8; --muted:#b4b2a9; --faint:#888780; --line:#444441;
  --red:#ff2d2d; --orange:#ff9500; --yellow:#e6c84a; --blue:#2f8bff; --gray:#b4b2a9; --green:#22c55e; --hint:#85b7eb; }}
body {{ background:var(--bg); color:var(--text); font:12.5px/1.45 system-ui,-apple-system,"Segoe UI",sans-serif; margin:0; padding:24px 16px; }}
main {{ max-width:1100px; margin:0 auto; }}
h1 {{ font-size:18px; margin:0 0 6px; }} h2 {{ font-size:15px; margin:32px 0 10px; }}
.muted {{ color:var(--muted); }} .faint {{ color:var(--faint); }}
section {{ margin:18px 0; }}
.row {{ display:flex; align-items:center; gap:10px; background:var(--panel); border:1px solid var(--line); border-radius:6px; padding:8px 12px; }}
.row b {{ font-size:15px; }}
.cards {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(min(300px,100%),1fr)); gap:10px; margin:10px 0 0 22px; }}
.card {{ background:var(--card); border:1px solid var(--line); border-radius:6px; padding:10px 12px; display:flex; flex-direction:column; gap:5px; }}
.when {{ display:flex; align-items:center; gap:6px; color:var(--faint); font-size:11px; }}
.title {{ font-weight:600; font-size:13.5px; }}
.detail {{ color:var(--muted); }}
.btns {{ display:flex; flex-wrap:wrap; gap:6px; justify-content:flex-end; margin-top:2px; }}
.btn {{ border:1px solid var(--line); border-radius:6px; padding:2px 10px; background:#353532; }}
.btn.hid {{ border-style:dashed; color:var(--faint); background:none; font-size:11px; }}
.nobtn {{ color:var(--faint); font-size:11px; font-style:italic; }}
.key {{ color:#6b6a65; font:10.5px ui-monospace,Menlo,Consolas,monospace; }}
.ph {{ color:var(--hint); border-bottom:1px dotted var(--hint); }}
.flag {{ margin-left:auto; background:var(--yellow); color:#1f1e1c; border-radius:9px; padding:0 7px; font-weight:700; font-size:11px; text-decoration:none; }}
.row .flag {{ margin-left:8px; }}
table.words {{ border-collapse:collapse; width:100%; }}
table.words td {{ border-top:1px solid var(--line); padding:5px 8px; vertical-align:top; }}
td.k {{ color:#6b6a65; font:10.5px ui-monospace,Menlo,Consolas,monospace; width:260px; }}
ol.notes li {{ margin:6px 0; }} ol.notes li:target {{ background:#3a3524; }}
code {{ font:11px ui-monospace,Menlo,Consolas,monospace; }}
@media (max-width:600px) {{ .cards {{ margin-left:0; }} td.k {{ width:auto; }} }}
</style></head><body><main>
<h1>The doctor's messages</h1>
<p class="muted">Every message of the doctor, from <code>en.toml</code> at <code>{COMMIT}</code>: one row per group, then each card as
it shows, with its level and when. <span class="ph">Blue dotted</span> words are filled in by the app (a sample here;
hover for the name). Dashed buttons are planned but hidden until their flow is built. The small gray line is the
key in <code>en.toml</code>. A card has no sign of its own in the window (its row has it): the sign here is
the level. The yellow numbers are notes, at the bottom; <a class="flag" style="margin-left:0" href="#n{VOICE}">{VOICE}</a> is about every card.</p>
<h2>The cards, by group</h2>
{"".join(body)}
{toasts}
{around}
{turn_on}
{checkup}
{report}
{waiter}
{go}
<h2>Notes</h2>
<ol class="notes">{notes_html}</ol>
<p class="faint">{"Keys under [setup] not shown here: " + ", ".join(unused) + "." if unused else "Every [setup] key is on this page."}</p>
</main><script>{SIGN_JS}</script></body></html>'''
open(OUT, "w").write(page)
print(len(NOTES), "notes;", "unused:", unused)
