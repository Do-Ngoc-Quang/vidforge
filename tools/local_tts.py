"""Long-lived VieNeu-TTS worker for VidForge's local voice provider.

Protocol (one JSON object per line):
  stdin : {"text": "...", "voice": "preset id or empty", "out": "C:/x.wav"}
  stdout: {"ready": true} once, then per request {"ok": true, "seconds": 7.6} or {"ok": false, "error": "..."}
Everything the libraries print goes to stderr so stdout stays clean.
"""
import json
import os
import sys

proto = os.fdopen(os.dup(sys.stdout.fileno()), "w", encoding="utf-8")
sys.stdout = sys.stderr


def send(obj):
    proto.write(json.dumps(obj, ensure_ascii=False) + "\n")
    proto.flush()


try:
    from vieneu import Vieneu

    tts = Vieneu(os.environ.get("VIDFORGE_TTS_MODE", "v3turbo"))
    presets = {v for _, v in tts.list_preset_voices()}
except Exception as e:  # report instead of dying silently
    send({"ready": False, "error": f"không tải được VieNeu: {e}"})
    sys.exit(1)
send({"ready": True})

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    try:
        req = json.loads(line)
        kw = {"voice": req["voice"]} if req.get("voice") in presets else {}
        audio = tts.infer(text=req["text"], **kw)
        tts.save(audio, req["out"])
        send({"ok": True, "seconds": len(audio) / tts.sample_rate})
    except Exception as e:
        send({"ok": False, "error": str(e)})
