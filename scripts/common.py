"""Shared scoring helpers for the eval probes."""
import re
import string


def normalize(s):
    s = str(s).lower()
    s = "".join(ch for ch in s if ch not in string.punctuation)
    return " ".join(s.split())


def clean_output(text):
    """Drop spinner/banner/control noise and llama.cpp log lines; keep the answer."""
    text = re.sub(r"[^\x20-\x7e\n]", "", text)
    lines = [l.strip() for l in text.splitlines() if l.strip()]
    lines = [
        l
        for l in lines
        if "Loading model" not in l
        and not l.startswith(
            (
                "llama_",
                "load_",
                "print_info",
                "main:",
                "build:",
                "system_info",
                "ggml_",
                "common_",
                "Exiting",
                "[ Prompt:",
                ">",
            )
        )
    ]
    return lines[-1] if lines else ""


def f1(pred, gold):
    p, g = normalize(pred).split(), normalize(gold).split()
    if not p or not g:
        return 0.0
    counts = {}
    for w in p:
        counts[w] = counts.get(w, 0) + 1
    hits = 0
    for w in g:
        if counts.get(w, 0) > 0:
            hits += 1
            counts[w] -= 1
    if hits == 0:
        return 0.0
    precision, recall = hits / len(p), hits / len(g)
    return 2 * precision * recall / (precision + recall)
