"""Write a 1000 cue English SRT file for timing tests."""
import sys

lines = [
    "Hey, are you coming tonight?",
    "I told you not to touch my car.",
    "We need to leave before the storm hits.",
    "Do you remember the first time we met?",
    "- Where are you going?\n- Home. I'm tired.",
    "That's not what I meant and you know it.",
    "Call me when you get there, okay?",
    "The meeting starts at 9:30 tomorrow morning.",
    "I can't believe you did this for me.",
    "Let's get out of here before they see us.",
]
out = sys.argv[1] if len(sys.argv) > 1 else "long.srt"
count = int(sys.argv[2]) if len(sys.argv) > 2 else 1000
with open(out, "w", encoding="utf-8", newline="\r\n") as f:
    for i in range(count):
        s = i * 3000
        e = s + 2500
        def ts(ms):
            return f"{ms//3600000:02}:{ms//60000%60:02}:{ms//1000%60:02},{ms%1000:03}"
        # Vary the text so the cache does not hide the real cost.
        text = lines[i % len(lines)]
        if i >= len(lines):
            text = text.replace(".", f", number {i}.", 1) if "." in text else text + f" ({i})"
        f.write(f"{i+1}\n{ts(s)} --> {ts(e)}\n{text}\n\n")
