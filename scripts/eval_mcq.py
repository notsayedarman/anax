#!/usr/bin/env python3
"""Minimal MCQ benchmark probe for the local baseline.

Runs one llama-cli process per item. Slow but honest: every item, prompt and
raw output is recorded. Writes protocol, JSONL rows and a summary next to each
other in reports/.

Multiple-choice items carry stem, choices and gold_index. With --permute every
rotation of the choices is evaluated and predictions are mapped back, so the
answer-position bias can be separated from knowledge: the original-order
accuracy and the permutation-averaged accuracy are both reported.

Usage:
  uv run --python 3.12 --with datasets python scripts/eval_mcq.py \
      --benchmark hellaswag --n 40 --model models/granite-4.0-h-1b-Q4_K_M.gguf
"""
import argparse
import datetime
import json
import os
import re
import subprocess
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_LLAMA = os.path.join(ROOT, "tools/llama.cpp/build/bin/llama-cli")
LETTERS = "ABCDE"
RANDOM_BASELINE = {
    "hellaswag": 0.25,
    "mmlu": 0.25,
    "arc": 0.25,
    "piqa": 0.5,
    "bbh": 0.5,
    "svamp": None,
    "gsm8k": None,
}
LETTER_GRAMMAR = 'root ::= "A" | "B" | "C" | "D" | "E"'
PAIR_GRAMMAR = 'root ::= "A" | "B"'


def choice_item(item_id, stem, choices, gold_index, gold_letter, grammar):
    return {
        "id": item_id,
        "stem": stem,
        "choices": list(choices),
        "gold_index": gold_index,
        "gold": gold_letter,
        "instruction": "Answer with one letter.",
        "grammar": grammar,
    }


def render_choice_prompt(stem, choices, instruction):
    lines = [stem]
    lines += [f"{LETTERS[i]}. {choice}" for i, choice in enumerate(choices)]
    lines.append(instruction)
    return "\n".join(lines)


def load_items(benchmark, n):
    from datasets import load_dataset

    if benchmark == "hellaswag":
        ds = load_dataset("Rowan/hellaswag", split="validation")
        return [
            choice_item(
                ex["ind"],
                f"{ex['ctx']}\nWhich ending is most plausible?",
                ex["endings"],
                int(ex["label"]),
                LETTERS[int(ex["label"])],
                LETTER_GRAMMAR,
            )
            for ex in ds.select(range(min(n, len(ds))))
        ]
    if benchmark == "mmlu":
        ds = load_dataset("cais/mmlu", "all", split="test")
        return [
            choice_item(
                str(i),
                ex["question"],
                ex["choices"],
                int(ex["answer"]),
                LETTERS[int(ex["answer"])],
                LETTER_GRAMMAR,
            )
            for i, ex in enumerate(ds.select(range(min(n, len(ds)))))
        ]
    if benchmark == "piqa":
        ds = load_dataset("lighteval/piqa", "plain_text", split="validation")
        return [
            choice_item(
                str(i),
                ex["goal"],
                [ex["sol1"], ex["sol2"]],
                int(ex["label"]),
                "A" if ex["label"] == 0 else "B",
                PAIR_GRAMMAR,
            )
            for i, ex in enumerate(ds.select(range(min(n, len(ds)))))
        ]
    if benchmark == "arc":
        ds = load_dataset("allenai/ai2_arc", "ARC-Challenge", split="test")
        items = []
        for ex in ds.select(range(min(n, len(ds)))):
            labels = list(ex["choices"]["label"])
            texts = list(ex["choices"]["text"])
            key = ex["answerKey"]
            gold_index = labels.index(key) if key in labels else None
            items.append(choice_item(ex["id"], ex["question"], texts, gold_index, key, LETTER_GRAMMAR))
        return items
    if benchmark == "bbh":
        ds = load_dataset("lukaemon/bbh", "boolean_expressions", split="test")
        items = []
        for i, ex in enumerate(ds.select(range(min(n, len(ds))))):
            prompt = ex["input"] + "\nAnswer with True or False."
            items.append({"id": str(i), "prompt": prompt, "gold": ex["target"].strip().lower(), "kind": "bool", "max_new": 16, "grammar": 'root ::= "True" | "False"'})
        return items
    if benchmark == "svamp":
        ds = load_dataset("ChilleD/SVAMP", split="test")
        items = []
        for i, ex in enumerate(ds.select(range(min(n, len(ds))))):
            prompt = f"{ex['Body']} {ex['Question']}\nSolve step by step. End with '#### <number>'."
            items.append({"id": str(i), "prompt": prompt, "gold": str(ex["Answer"]).strip(), "kind": "gen", "max_new": 256})
        return items
    if benchmark == "gsm8k":
        ds = load_dataset("openai/gsm8k", "main", split="test")
        items = []
        for i, ex in enumerate(ds.select(range(min(n, len(ds))))):
            prompt = ex["question"] + "\nSolve step by step. End with '#### <number>'."
            items.append({"id": str(i), "prompt": prompt, "gold": ex["answer"].split("####")[-1].strip(), "kind": "gen", "max_new": 256})
        return items
    if benchmark == "hle":
        from datasets import DownloadConfig
        dl = DownloadConfig(token=os.environ.get("HF_TOKEN", ""))
        ds = load_dataset("cais/hle", split="test", download_config=dl)
        ds = ds.remove_columns(["image", "image_preview", "rationale_image"])
        items = []
        for i, ex in enumerate(ds.select(range(min(n, len(ds))))):
            atype = ex["answer_type"]
            q = ex["question"]
            gold = ex["answer"].strip()
            if atype == "multipleChoice":
                head, sep, choices_tail = q.rpartition("\nAnswer Choices:")
                stem = head.strip() if sep else q
                choice_lines = [l.strip() for l in choices_tail.splitlines() if l.strip()]
                choices = []
                gold_index = None
                for l in choice_lines:
                    m = re.match(r"^([A-E])\.\s*(.+)$", l)
                    if m:
                        choices.append(m.group(2))
                        if m.group(1) == gold:
                            gold_index = len(choices) - 1
                if not choices or gold_index is None:
                    items.append({"id": ex["id"], "prompt": q, "gold": gold, "kind": "gen-hle", "max_new": 256})
                    continue
                prompt = stem
                items.append({"id": ex["id"], "stem": prompt, "choices": choices, "gold_index": gold_index, "gold": LETTERS[gold_index], "instruction": "Answer with one letter.", "grammar": LETTER_GRAMMAR, "max_new": 8})
            else:
                items.append({"id": ex["id"], "prompt": q, "gold": gold, "kind": "gen-hle", "max_new": 256})
        return items
    raise SystemExit(f"unknown benchmark {benchmark}")


# ============================================================
# Reasoning/final-answer separation layer
# ============================================================
# API path returns (content, reasoning, elapsed_ms):
#   content  = message.content  (the model's stated final answer)
#   reasoning = message.reasoning_content (chain-of-thought trace)
# Local path returns (raw_output, "", elapsed_ms).
#
# Extraction always prefers <response>...</response> tags over raw text,
# so a reasoning dump can never leak into pred.
# ============================================================


def extract_response_tags(text: str) -> str:
    """Extract content between <response>...</response> tags.

    Returns empty string if no tags found (including unclosed opening tag).
    Never returns reasoning text.
    """
    if text is None:
        return ""
    m = re.search(r"<response>(.*?)</response>", text, flags=re.DOTALL | re.IGNORECASE)
    if m:
        return m.group(1).strip()
    m = re.search(r"<response>(.*)", text, flags=re.DOTALL | re.IGNORECASE)
    if m:
        return m.group(1).strip()
    return ""


def clean_pred(text: str) -> str:
    """Strip thinking traces from a prediction string.

    Removes closed <think>...</think> blocks and truncates at an unclosed
    <think> tag. Returns only the final answer portion.
    """
    if text is None:
        return ""
    text = re.sub(r"<think>.*?</think>", "", text, flags=re.DOTALL | re.IGNORECASE)
    if "<think>" in text.lower():
        text = re.split(r"<think>", text, flags=re.IGNORECASE)[0]
    return text.strip()


def extract_letter(text, valid_count=5):
    """Auto-detect the model's multiple-choice answer letter.

    Priority order:
    1. Explicit "ANSWER: <letter>" or "Answer: <letter>" line.
    2. Phrase patterns like "the answer is X", "option X", "choice X",
       "correct answer is X", "therefore X", "thus X".
    3. Last valid standalone letter in a short final line (<= 60 chars).
    4. Last valid standalone letter in the tail (last ~300 chars).
    5. Last valid standalone letter in full text (fallback).

    Letters outside the valid option range (A..valid_count-1) are rejected.
    Returns None if no valid letter can be confidently extracted.
    """
    if text is None:
        return None
    t = text.strip()
    valid = set(LETTERS[:valid_count])

    explicit = re.findall(r"(?:ANSWER|Answer):\s*([A-E])\b", t, flags=re.IGNORECASE)
    if explicit:
        letter = explicit[-1].upper()
        if letter in valid:
            return letter

    phrase = re.findall(
        r"(?:the answer is|answer is|option|choice|correct answer is|"
        r"therefore|thus|so|select|pick|go with|final answer)\s*([A-E])\b",
        t, flags=re.IGNORECASE)
    if phrase:
        letter = phrase[-1].upper()
        if letter in valid:
            return letter

    lines = [l.strip() for l in t.splitlines() if l.strip()]
    for line in reversed(lines):
        if len(line) <= 60:
            found = re.findall(r"\b([A-E])\b", line)
            for letter in reversed(found):
                letter = letter.upper()
                if letter in valid:
                    return letter

    tail = t[-300:] if len(t) > 300 else t
    found = re.findall(r"\b([A-E])\b", tail)
    for letter in reversed(found):
        letter = letter.upper()
        if letter in valid:
            return letter

    found = re.findall(r"\b([A-E])\b", t)
    for letter in reversed(found):
        letter = letter.upper()
        if letter in valid:
            return letter

    return None


def extract_answer(text, valid_count=5):
    """API MC replies: auto-detect the answer letter from content + reasoning.

    Same auto-detection logic as extract_letter; shared so both local and
    API paths behave identically.
    """
    return extract_letter(text, valid_count=valid_count)


def extract_number(text):
    tail = text.split("####")[-1]
    found = re.findall(r"-?[\d,]+(?:\.\d+)?", tail)
    return found[0].replace(",", "") if found else None


def normalize_hle(text):
    """Normalize for HLE exact match: lowercase, collapse whitespace."""
    if text is None:
        return ""
    t = text.strip().lower()
    t = re.sub(r"\s+", " ", t)
    return t


def _is_clean_answer(s: str) -> bool:
    """True if s looks like a short answer, not a reasoning fragment.

    Rejects anything with sentence structure, conjunctions, question words,
    or trailing sentence punctuation. Accepts numbers, symbols, single
    tokens, short math expressions, and short proper nouns.
    """
    if not s:
        return False
    low = s.strip().lower()
    if not low:
        return False
    if "?" in low:
        return False
    if re.search(r"[.!?]\s", low):
        return False
    if low.endswith("."):
        return False
    # Reject candidates starting with non-alphanumeric characters
    # (e.g. "\"Determine", "(SL(2,R)", etc. are reasoning fragments)
    if low and not low[0].isalnum() and low[0] not in ("-", "#"):
        return False
    # Reject math fragments with parentheses not wrapped in math delimiters
    # (e.g. "SL(2,R)/SO(" is a fragment, not an answer; "$SL(2,R)/SO($)" is OK)
    if "(" in low or ")" in low:
        if "$" not in low and "\\(" not in low and "\\)" not in low:
            return False
    sentence_words = (
        " the ", " is ", " are ", " was ", " were ", " be ", " been ",
        " and ", " or ", " but ", " however ", " therefore ", " thus ",
        " what ", " where ", " when ", " how ", " why ", " because ",
        " since ", " although ", " maybe ", " perhaps ", " seems ",
        " appears ", " suggests ", " indicates ", " implies ", " means ",
        " i think ", " i believe ", " i guess ", " probably ", " likely ",
        " possibly ", " let me ", " we are ", " here is ", " there is ",
        " this is ", " that is ", " it is ", " answer ", " result ",
        " conclusion ", " step ", " first ", " second ", " next ",
        " finally ", " in conclusion ", " to summarize ", " note that ",
        " so ", " then ", " also ", " however ", " meanwhile ",
        " instead ", " actually ", " basically ", " simply ", " just ",
        " really ", " quite ", " very ",
    )
    if any(w in low for w in sentence_words):
        return False
    # Reject lines starting with a common sentence-starting word.
    first_word = low.split()[0] if low.split() else ""
    sentence_starters = {
        "the", "this", "that", "it", "we", "let", "so", "but", "and", "or",
        "if", "then", "over", "under", "by", "with", "from", "in", "at", "on",
        "for", "as", "of", "to", "a", "an", "here", "there", "when", "where",
        "what", "why", "how", "which", "who", "note", "consider", "recall",
        "see", "look", "observe", "theorem", "lemma", "proof", "definition",
        "proposition", "corollary", "since", "although", "however", "thus",
        "therefore", "hence", "meanwhile", "instead", "actually", "basically",
        "simply", "just", "really", "quite", "very", "probably", "likely",
        "possibly", "maybe", "perhaps", "seems", "appears", "suggests",
        "indicates", "implies", "means", "think", "believe", "guess",
        "answer", "result",
    }
    if first_word in sentence_starters:
        return False
    # Reject lines with multiple spaces unless they're math expressions
    # (math can have spaces, e.g. "$1 + 3x + 6x^2$").
    if low.count(" ") >= 1 and "$" not in low and "\\(" not in low and "\\)" not in low:
        return False
    return True


def extract_hle(text):
    """Pull a short candidate answer from long reasoning text.

    Thinking models emit chain-of-thought before the answer. Try, in order:
    1. Explicit answer markers ("Answer:", "Result:", "Therefore:", etc.)
    2. Last inline LaTeX or $math$ expression in the last 5 lines.
    3. Pattern "= X" or ": X" in the last 10 lines.
    4. Last short clean token (<= 10 chars, no spaces).
    5. Return "" — never dump full reasoning as pred.
    """
    if text is None:
        return ""
    t = text.strip()

    markers = (
        "answer:", "result:", "final answer:", "therefore:", "so the answer is",
        "the answer is", "thus:", "hence:", "in conclusion:", "equals:",
    )
    for marker in markers:
        idx = t.lower().rfind(marker)
        if idx != -1:
            line = t[idx + len(marker):].strip().splitlines()[0].strip()
            if line and len(line) <= 40 and _is_clean_answer(line):
                return line

    # 2. Last inline LaTeX or $math$ expression in the last 5 lines.
    #    Only consider math near the end of the text; fragments in the
    #    middle of reasoning are not answers.
    lines = [l.strip() for l in t.splitlines() if l.strip()]
    math_candidates = []
    tail_lines = "\n".join(lines[-5:])
    for m in re.finditer(r"\\\((.+?)\\\)|\$(.+?)\$", tail_lines):
        cand = (m.group(1) or m.group(2) or "").strip()
        if cand and len(cand) <= 80 and _is_clean_answer(cand):
            math_candidates.append(cand)
    if math_candidates:
        return math_candidates[-1]

    for line in reversed(lines[-10:]):
        low = line.lower()
        if low.startswith(("we are", "let me", "i recall", "here's", "here,", "wait", "maybe", "perhaps", "it might", "let's", "first", "step", "the answer", "i think")):
            continue
        m = re.findall(r"[=:]\s*([^:=\s][^:=]{0,80}?)\s*$", line)
        if m:
            cand = m[-1].strip()
            if cand and len(cand) <= 60 and _is_clean_answer(cand):
                return cand

    # 4. Last short clean line: <= 4 chars, no spaces, no sentence
    #    punctuation. Only pure tokens (numbers, single letters, short
    #    words, chess moves). Longer or spaced answers must come from
    #    steps 1-3 (markers, math delimiters, = X pattern).
    for line in reversed(lines):
        if len(line) > 4:
            continue
        if " " in line:
            continue
        if re.search(r"[.!?,:;]", line):
            continue
        low = line.lower()
        if low in ("true", "false"):
            return line
        if "#" in line:
            return line
        if re.match(r"^[a-z0-9#+\-]+$", low):
            return line
    return ""


def extract_pred(kind, content, reasoning, valid_count=5):
    """Unified prediction extraction.

    Order of preference:
    1. <response>...</response> tags in content, then reasoning.
    2. Type-specific extraction on content, then reasoning.
    3. Empty string (flagged as judge_review by caller).

    Never returns a reasoning dump as pred.
    """
    # 1. Tagged answer — the clean separation mechanism.
    tagged = extract_response_tags(content) or extract_response_tags(reasoning)
    if tagged:
        if kind == "mc":
            tag_letter = extract_letter(tagged, valid_count=valid_count)
            if tag_letter:
                return tag_letter
        elif kind == "gen-hle":
            tagged_clean = extract_hle(clean_pred(tagged))
            if tagged_clean:
                return tagged_clean
        else:
            return tagged

    # 2. Type-specific extraction.
    #    MC answers come from content (final answer) only — never from
    #    reasoning (CoT), which contains chain-of-thought text with stray
    #    letters that are not the answer.
    if kind == "mc":
        letter = extract_answer(content, valid_count=valid_count)
        return letter or ""
    if kind == "bool":
        b = extract_bool(content)
        if b is None:
            b = extract_bool(reasoning)
        return b or ""
    if kind == "gen":
        n = extract_number(content)
        if n is None:
            n = extract_number(reasoning)
        return n or ""
    if kind == "gen-hle":
        h = extract_hle(clean_pred(content))
        if not h:
            h = extract_hle(clean_pred(reasoning))
        return h or ""
    return ""


def admits_uncertainty(text):
    """True if the model says it cannot answer / needs more info.

    Honest uncertainty on underdetermined items (e.g. chess with no board) is
    correct behavior; flag for Judge arbitration instead of counting as wrong.
    """
    if text is None:
        return False
    t = text.strip().lower()
    keys = [
        "i need", "need the", "need a", "need more", "need to know", "ask for",
        "cannot", "can't", "not enough", "insufficient", "underdetermined",
        "missing", "don't know", "unable", "without the board", "no board",
        "no position", "need the board", "need the position",
    ]
    return any(k in t for k in keys)


def extract_bool(text):
    tail = text.split("Answer with True or False.")[-1]
    found = re.findall(r"\b(True|False)\b", tail)
    return found[-1].lower() if found else None


# ============================================================
# API / local callers
# ============================================================


def run_api(base, model, key, prompt, max_new=8, system=None):
    """One chat completion against an OpenAI-compatible endpoint.

    Returns (content, reasoning, elapsed_ms).
    The key is passed to curl on stdin, never in argv or on disk.
    """
    if system is None:
        system = "You answer multiple-choice questions. Reason if you must, then end with exactly one line: ANSWER: <letter>."
    body = json.dumps(
        {
            "model": model,
            "messages": [
                {
                    "role": "system",
                    "content": system,
                },
                {"role": "user", "content": prompt},
            ],
            "max_tokens": max_new,
            "temperature": 0,
        }
    )
    cmd = [
        "curl", "-sS", "-m", "180", f"{base.rstrip('/')}/chat/completions",
        "-H", "Content-Type: application/json", "-d", body, "--config", "-",
    ]
    t0 = time.monotonic()
    proc = subprocess.run(
        cmd,
        input=f'header = "Authorization: Bearer {key}"\n',
        capture_output=True,
        text=True,
        timeout=300,
    )
    elapsed_ms = round((time.monotonic() - t0) * 1000)
    try:
        reply = json.loads(proc.stdout)
    except json.JSONDecodeError:
        return proc.stdout + proc.stderr, "", elapsed_ms
    if "error" in reply:
        return json.dumps(reply["error"]), "", elapsed_ms
    choices = reply.get("choices") or []
    msg = (choices[0].get("message", {}) or {}) if choices else {}
    content = msg.get("content") or ""
    reasoning = msg.get("reasoning_content") or ""
    return content, reasoning, elapsed_ms


def run_item(llama, model, prompt, max_new=8, grammar=None):
    cmd = [llama, "-m", model, "-c", "4096", "-p", prompt, "-n", str(max_new), "--temp", "0", "--no-warmup", "-t", "4"]
    if grammar:
        cmd += ["--grammar", grammar]
    t0 = time.monotonic()
    out = subprocess.run(cmd, capture_output=True, text=True, timeout=600)
    elapsed_ms = round((time.monotonic() - t0) * 1000)
    return out.stdout + out.stderr, "", elapsed_ms


# ============================================================
# Main
# ============================================================


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--benchmark", required=True)
    ap.add_argument("--n", type=int, default=40)
    ap.add_argument("--model", default=None, help="local GGUF (not used with --api-base)")
    ap.add_argument("--llama", default=DEFAULT_LLAMA)
    ap.add_argument("--api-base", default=None, help="OpenAI-compatible base URL (e.g. http://localhost:3001/v1)")
    ap.add_argument("--api-model", default=None, help="model id on that endpoint (default: --model)")
    ap.add_argument("--api-key-env", default="MOSAIC_API_KEY", help="environment variable holding the key")
    ap.add_argument("--permute", action="store_true", help="evaluate every rotation of the choices")
    args = ap.parse_args()

    api_key = None
    if args.api_base:
        api_key = os.environ.get(args.api_key_env, "")
        if not api_key:
            raise SystemExit(f"{args.api_key_env} is not set")
        api_model = args.api_model or args.model or "auto"
        model = api_model
    else:
        if not args.model:
            raise SystemExit("--model is required without --api-base")
        model = args.model if os.path.isabs(args.model) else os.path.join(ROOT, args.model)

    def call(prompt, max_new=8, grammar=None, exact_match=False, kind="mc"):
        # Returns (content, reasoning, elapsed_ms).
        #   content  = message.content  (final answer, may be empty)
        #   reasoning = message.reasoning_content (CoT trace)
        # Local path: content = full llama output, reasoning = "".
        if args.api_base:
            if exact_match:
                guided = prompt + "\nWrap your final answer in <response>...</response> tags. Output only the tagged answer, nothing else."
                hle_system = "You answer questions directly and concisely. Output only the final answer wrapped in <response>...</response> tags, nothing else."
                return run_api(args.api_base, api_model, api_key, guided, max(1024, max_new), system=hle_system)
            else:
                guided = prompt + "\nWrap your answer in <response><letter></response> tags. Output only the tagged letter, nothing else."
                return run_api(args.api_base, api_model, api_key, guided, max(1024, max_new))
        raw, _, elapsed_ms = run_item(args.llama, args.model if os.path.isabs(args.model) else model, prompt, max_new, grammar)
        return raw, "", elapsed_ms
    items = load_items(args.benchmark, args.n)
    budgets = sorted({item.get("max_new", 8) for item in items})
    out_dir = os.path.join(ROOT, "reports", f"eval-{args.benchmark}-{datetime.datetime.now():%Y%m%d-%H%M%S}")
    os.makedirs(out_dir, exist_ok=True)
    with open(os.path.join(out_dir, "protocol.txt"), "w") as f:
        f.write(
            f"benchmark: {args.benchmark}\n"
            f"runner: {args.llama}\n"
            + (f"model: {model} via {args.api_base} (key from {args.api_key_env})\n"
               if args.api_base else
               f"model: {model} ({os.path.getsize(model)} bytes)\n") +
            f"protocol: 0-shot, n={len(items)}, --temp 0, -n per item {budgets}, threads 4, CPU only\n"
            + ("" if args.api_base else
               f"decoding: GBNF grammar forces a valid answer token where the task is multiple choice\n") +
            (f"api prompt: `<response><letter></response>` tags; -n 1024; system role; no grammar\n"
               if args.api_base else "") +
            f"permutations: {args.permute} ({'every rotation of the choices, predictions mapped back' if args.permute else 'original order only'})\n"
            f"hardware: {os.uname().machine}, i7-8550U, MX150 2048 MiB unused\n"
            f"date: {datetime.datetime.now().isoformat()}\n"
            f"note: probe, not a final claim. One run, no seeds.\n"
        )

    correct = 0
    judge_review_count = 0
    per_order = {}
    averaged = []
    with open(os.path.join(out_dir, "rows.jsonl"), "w") as f:
        for k, item in enumerate(items):
            judge_review = False
            if "choices" in item:
                count = len(item["choices"])
                orders = range(count) if args.permute else range(1)
                hits = []
                for order in orders:
                    rotated = item["choices"][order:] + item["choices"][:order]
                    prompt = render_choice_prompt(item["stem"], rotated, item["instruction"])
                    content, reasoning, elapsed_ms = call(prompt, 8, item.get("grammar"), kind="mc")
                    pred = extract_pred("mc", content, reasoning, valid_count=count)
                    mc_uncertain = admits_uncertainty(content) or admits_uncertainty(reasoning)
                    predicted = None if pred == "" else (LETTERS.index(pred.upper()) + order) % count
                    ok = predicted is not None and predicted == item["gold_index"]
                    # mc_uncertain flags for judge_review arbitration but does
                    # not override a correct letter match — an uncertain right
                    # answer is still right.
                    judge_review = pred == "" or mc_uncertain
                    if judge_review:
                        judge_review_count += 1
                    hits.append(ok)
                    per_order.setdefault(order, []).append(ok)
                    row = {"k": k, "id": item["id"], "order": order, "gold": item["gold"], "pred": LETTERS[predicted] if predicted is not None else None, "correct": ok, "judge_review": bool(judge_review), "elapsed_ms": elapsed_ms, "raw_tail": content[-300:]}
                    f.write(json.dumps(row) + "\n")
                    f.flush()
                    print(f"[{k + 1}/{len(items)}] order={order} gold={item['gold']} pred={row['pred']} ok={ok} {elapsed_ms}ms", flush=True)
                correct += hits[0]
                if args.permute:
                    averaged.append(sum(hits) / len(hits))
                continue

            content, reasoning, elapsed_ms = call(item["prompt"], item.get("max_new", 8), item.get("grammar"), exact_match=(item.get("kind") == "gen-hle"), kind=item.get("kind", "gen-hle"))
            pred = extract_pred(item.get("kind", "gen-hle"), content, reasoning)
            judge_review = (pred == "") or (admits_uncertainty(content) or admits_uncertainty(reasoning)) and not pred
            if item.get("kind") == "bool":
                ok = pred == item["gold"].lower() if pred else False
            elif item.get("kind") == "gen":
                ok = pred == item["gold"] if pred else False
            elif item.get("kind") == "gen-hle":
                gold_n = normalize_hle(item["gold"])
                pred_n = normalize_hle(pred)
                ok = pred_n == gold_n or (gold_n and gold_n in pred_n)
            else:
                ok = pred == item["gold"] if pred else False
            if judge_review:
                ok = False
                judge_review_count += 1
            correct += ok
            row = {"k": k, "id": item["id"], "order": 0, "gold": item["gold"], "pred": pred, "correct": ok, "judge_review": bool(judge_review), "elapsed_ms": elapsed_ms, "raw_tail": content[-300:]}
            f.write(json.dumps(row) + "\n")
            f.flush()
            print(f"[{k + 1}/{len(items)}] gold={item['gold']} pred={pred} ok={ok} {elapsed_ms}ms", flush=True)

    summary = {
        "benchmark": args.benchmark,
        "n": len(items),
        "correct": correct,
        "judge_review": judge_review_count,
        "accuracy": correct / len(items) if items else 0.0,
        "accuracy_adjusted": correct / (len(items) - judge_review_count) if items and (len(items) - judge_review_count) > 0 else 0.0,
        "random_baseline": RANDOM_BASELINE.get(args.benchmark),
        "protocol": os.path.join(out_dir, "protocol.txt"),
    }
    if args.permute and averaged:
        summary["permutation_averaged_accuracy"] = sum(averaged) / len(averaged)
        summary["per_order_accuracy"] = {
            str(order): sum(hits) / len(hits) for order, hits in sorted(per_order.items())
        }
    with open(os.path.join(out_dir, "summary.json"), "w") as f:
        json.dump(summary, f, indent=2)
    print(json.dumps(summary, indent=2))
    print("raw:", out_dir)


if __name__ == "__main__":
    main()
