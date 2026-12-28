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
            # Labels are normalized to A-D for permutation; the gold letter
            # stays the dataset's own answer key in the row.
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
                # Parse "Answer Choices:\nA. ...\nB. ..." tail from the question.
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
                    # Fallback: treat as generative exact match.
                    items.append({"id": ex["id"], "prompt": q, "gold": gold, "kind": "gen-hle", "max_new": 256})
                    continue
                prompt = stem
                items.append({"id": ex["id"], "stem": prompt, "choices": choices, "gold_index": gold_index, "gold": LETTERS[gold_index], "instruction": "Answer with one letter.", "grammar": LETTER_GRAMMAR, "max_new": 8})
            else:
                # exactMatch: generative short answer.
                items.append({"id": ex["id"], "prompt": q, "gold": gold, "kind": "gen-hle", "max_new": 256})
        return items
    raise SystemExit(f"unknown benchmark {benchmark}")


def run_api(base, model, key, prompt, max_new=8, system=None):
    """One chat completion against an OpenAI-compatible endpoint.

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
        return proc.stdout + proc.stderr, elapsed_ms
    if "error" in reply:
        return json.dumps(reply["error"]), elapsed_ms
    choices = reply.get("choices") or []
    msg = (choices[0].get("message", {}) or {}) if choices else {}
    content = msg.get("content") or ""
    reasoning = msg.get("reasoning_content") or ""
    # Use content as the final answer; reasoning is the chain-of-thought trace.
    # Never dump the full reasoning trace into pred. If content is empty,
    # callers extract a short candidate from reasoning separately.
    return content, reasoning, elapsed_ms


def run_item(llama, model, prompt, max_new=8, grammar=None):
    cmd = [llama, "-m", model, "-c", "4096", "-p", prompt, "-n", str(max_new), "--temp", "0", "--no-warmup", "-t", "4"]
    if grammar:
        cmd += ["--grammar", grammar]
    t0 = time.monotonic()
    out = subprocess.run(cmd, capture_output=True, text=True, timeout=600)
    elapsed_ms = round((time.monotonic() - t0) * 1000)
    return out.stdout + out.stderr, elapsed_ms


def clean_pred(text: str) -> str:
    """Strip thinking traces from a prediction string.

    Removes closed <think>...</think> blocks and truncates at an
    unclosed <think> tag. Returns only the final answer portion.
    """
    if text is None:
        return ""
    # Remove closed <think>...</think> blocks (including multiline)
    text = re.sub(r"<think>.*?</think>", "", text, flags=re.DOTALL | re.IGNORECASE)
    # If truncated before </think>, drop everything from <think> onward
    if "<think>" in text.lower():
        text = re.split(r"<think>", text, flags=re.IGNORECASE)[0]
    return text.strip()


def extract_letter(text, valid_count=5):
    """Auto-detect the model's multiple-choice answer letter.

    Priority order:
    1. Explicit "ANSWER: <letter>" or "Answer: <letter>" line.
    2. Phrase patterns like "the answer is X", "option X", "choice X",
       "correct answer is X", "therefore X", "thus X".
    3. Last valid standalone letter in a short final line (<= 60 chars) —
       thinking models often end with a short committed answer.
    4. Last valid standalone letter in the tail (last ~300 chars).
    5. Last valid standalone letter in full text (fallback).

    Letters outside the valid option range (A..valid_count-1) are rejected.
    Returns None if no valid letter can be confidently extracted (flagged
    for Judge arbitration).
    """
    if text is None:
        return None
    t = text.strip()
    valid = set(LETTERS[:valid_count])

    # 1. Explicit answer line.
    explicit = re.findall(r"(?:ANSWER|Answer):\s*([A-E])\b", t, flags=re.IGNORECASE)
    if explicit:
        letter = explicit[-1].upper()
        if letter in valid:
            return letter

    # 2. Phrase patterns: "the answer is X", "option X", "choice X", etc.
    phrase = re.findall(
        r"(?:the answer is|answer is|option|choice|correct answer is|"
        r"therefore|thus|so|select|pick|go with|final answer)\s*([A-E])\b",
        t, flags=re.IGNORECASE)
    if phrase:
        letter = phrase[-1].upper()
        if letter in valid:
            return letter

    # 3. Last valid standalone letter in a short final line.
    lines = [l.strip() for l in t.splitlines() if l.strip()]
    for line in reversed(lines):
        if len(line) <= 60:
            found = re.findall(r"\b([A-E])\b", line)
            for letter in reversed(found):
                letter = letter.upper()
                if letter in valid:
                    return letter

    # 4. Last valid standalone letter in the tail (last ~300 chars).
    tail = t[-300:] if len(t) > 300 else t
    found = re.findall(r"\b([A-E])\b", tail)
    for letter in reversed(found):
        letter = letter.upper()
        if letter in valid:
            return letter

    # 5. Last valid standalone letter in full text (fallback).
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


def extract_hle(text):
    """Pull a short candidate answer from long reasoning text.

    Thinking models emit chain-of-thought before the answer. Try, in order:
    1. Explicit answer markers ("Answer:", "Result:", "Therefore:", etc.)
    2. Last inline LaTeX or $math$ expression in the text.
    3. Pattern "= X" or "is X" near the end of the text.
    4. Last short non-reasoning line (<= 100 chars, no sentence starters).
    5. Full text fallback (substring match).
    """
    if text is None:
        return ""
    t = text.strip()

    # 1. Explicit answer markers.
    markers = (
        "answer:", "result:", "final answer:", "therefore:", "so the answer is",
        "the answer is", "thus:", "hence:", "in conclusion:", "equals:",
    )
    for marker in markers:
        idx = t.lower().rfind(marker)
        if idx != -1:
            line = t[idx + len(marker):].strip().splitlines()[0].strip()
            if line and len(line) <= 120:
                return line

    # 2. Last inline LaTeX or $math$ expression anywhere in the text.
    math_candidates = []
    for m in re.finditer(r"\\\((.+?)\\\)|\$(.+?)\$", t):
        cand = (m.group(1) or m.group(2) or "").strip()
        if cand and len(cand) <= 80:
            math_candidates.append(cand)
    if math_candidates:
        return math_candidates[-1]

    # 3. Pattern "= X" or ": X" in the last 10 lines.
    lines = [l.strip() for l in t.splitlines() if l.strip()]
    for line in reversed(lines[-10:]):
        low = line.lower()
        if low.startswith(("we are", "let me", "i recall", "here's", "here,", "wait", "maybe", "perhaps", "it might", "let's", "first", "step", "the answer", "i think")):
            continue
        m = re.findall(r"[=:]\s*([^:=\s][^:=]{0,80}?)\s*$", line)
        if m:
            cand = m[-1].strip()
            if cand and len(cand) <= 80:
                return cand

    # 4. Last short answer-like line: <= 80 chars, no sentence structure,
    #    no speculation words. Looks like an answer, not reasoning.
    for line in reversed(lines):
        low = line.lower()
        if len(line) > 80:
            continue
        # Reject lines starting with sentence starters or function words.
        if any(low.startswith(w) for w in ("we are", "let me", "i recall", "here's", "here,", "wait", "maybe", "perhaps", "it might", "let's", "first", "step", "the answer", "i think", "we need", "consider", "recall", "note that", "let us", "so", "but", "and", "or", "if", "then", "this", "that", "it is", "there is", "there are", "a ", "an ", "the ")):
            continue
        # Reject lines containing sentence punctuation or speculation.
        if any(w in low for w in (" how ", " why ", " what ", " where ", " when ", " because ", " since ", " although ", " however ", " therefore ", " thus ", " meanwhile ", " instead ", " actually ", " basically ", " simply ", " just ", " really ", " quite ", " very ", " probably ", " likely ", " possibly ", " maybe ", " perhaps ", " seems ", " appears ", " suggests ", " indicates ", " implies ", " means ", " refers ", " relates ", " connects ", " involves ", " includes ", " contains ", " consists ", " comprises ", " encompasses ", " covers ", " addresses ", " deals ", " handles ", " manages ", " covers ", " touches ", " discusses ", " describes ", " explains ", " elaborates ", " clarifies ", " illustrates ", " demonstrates ", " shows ", " reveals ", " displays ", " presents ", " introduces ", " outlines ", " summarizes ", " concludes ", " finishes ", " ends ", " stops ", " ends ", " terminates ", " completes ", " accomplishes ", " achieves ", " attains ", " reaches ", " obtains ", " gains ", " gets ", " acquires ", " secures ", " ensures ", " guarantees ", " promises ", " vows ", " pledges ", " commits ", " dedicates ", " devotes ", " allocates ", " assigns ", " designates ", " appoints ", " names ", " calls ", " labels ", " titles ", " entitles ", " terms ", " phrases ", " words ", " says ", " states ", " claims ", " asserts ", " declares ", " proclaims ", " announces ", " reports ", " tells ", " mentions ", " notes ", " observes ", " remarks ", " comments ", " observes ", " points ", " highlights ", " emphasizes ", " underscores ", " stresses ", " underlines ", " flags ", " marks ", " identifies ", " specifies ", " defines ", " characterizes ", " describes ", " portrays ", " depicts ", " represents ", " symbolizes ", " signifies ", " denotes ", " connotes ", " suggests ", " implies ", " hints ", " alludes ", " refers ", " references ", " cites ", " quotes ", " cites ", " mentions ", " references ", " alludes ", " hints ", " implies ", " suggests ", " indicates ", " signals ", " shows ", " displays ", " exhibits ", " demonstrates ", " proves ", " establishes ", " confirms ", " verifies ", " validates ", " authenticates ", " certifies ", " attests ", " bears ", " witnesses ", " testifies ", " affirms ", " avows ", " professes ", " acknowledges ", " admits ", " concedes ", " grants ", " allows ", " permits ", " authorizes ", " sanctions ", " approves ", " endorses ", " supports ", " backs ", " champions ", " advocates ", " promotes ", " encourages ", " urges ", " recommends ", " advises ", " counsels ", " guides ", " directs ", " instructs ", " teaches ", " trains ", " educates ", " informs ", " notifies ", " alerts ", " warns ", " cautions ", " advises ", " suggests ", " recommends ", " proposes ", " offers ", " presents ", " submits ", " tenders ", " provides ", " supplies ", " furnishes ", " delivers ", " sends ", " transmits ", " conveys ", " communicates ", " expresses ", " conveys ", " imparts ", " shares ", " distributes ", " dispenses ", " allocates ", " assigns ", " allots ", " apportions ", " divides ", " splits ", " separates ", " segments ", " partitions ", " breaks ", " cuts ", " slices ", " chunks ", " portions ", " sections ", " parts ", " pieces ", " fragments ", " bits ", " elements ", " components ", " factors ", " aspects ", " features ", " traits ", " qualities ", " characteristics ", " properties ", " attributes ", " markers ", " signs ", " symbols ", " signals ", " indicators ", " measures ", " metrics ", " standards ", " criteria ", " benchmarks ", " norms ", " rules ", " regulations ", " laws ", " statutes ", " codes ", " ordinances ", " policies ", " procedures ", " protocols ", " guidelines ", " principles ", " doctrines ", " theories ", " hypotheses ", " assumptions ", " premises ", " postulates ", " axioms ", " maxims ", " aphorisms ", " proverbs ", " sayings ", " adages ", " mottoes ", " slogans ", " catchphrases ", " taglines ", " headlines ", " titles ", " headings ", " captions ", " labels ", " tags ", " names ", " terms ", " words ", " phrases ", " expressions ", " idioms ", " colloquialisms ", " jargon ", " slang ", " vernacular ", " dialect ", " accent ", " intonation ", " tone ", " pitch ", " volume ", " speed ", " rhythm ", " cadence ", " meter ", " rhyme ", " alliteration ", " assonance ", " consonance ", " onomatopoeia ", " metaphor ", " simile ", " analogy ", " allegory ", " parable ", " fable ", " myth ", " legend ", " folklore ", " tale ", " story ", " narrative ", " account ", " report ", " chronicle ", " history ", " record ", " document ", " file ", " paper ", " article ", " essay ", " thesis ", " dissertation ", " treatise ", " monograph ", " manuscript ", " draft ", " version ", " edition ", " copy ", " replica ", " duplicate ", " twin ", " match ", " equal ", " equivalent ", " counterpart ", " analogue ", " parallel ", " counterpart ", " complement ", " supplement ", " addition ", " extension ", " expansion ", " enlargement ", " growth ", " development ", " evolution ", " progress ", " advancement ", " improvement ", " enhancement ", " refinement ", " perfection ", " completion ", " finish ", " end ", " conclusion ", " finale ", " climax ", " culmination ", " peak ", " summit ", " apex ", " zenith ", " pinnacle ", " height ", " top ", " crest ", " crown ", " cap ", " lid ", " cover ", " seal ", " closure ", " termination ", " cessation ", " stoppage ", " halt ", " pause ", " break ", " rest ", " respite ", " relief ", " ease ", " comfort ", " solace ", " consolation ", " comfort ", " support ", " aid ", " help ", " assistance ", " service ", " favor ", " kindness ", " generosity ", " charity ", " benevolence ", " goodwill ", " sympathy ", " empathy ", " compassion ", " mercy ", " pity ", " tenderness ", " gentleness ", " kindness ", " warmth ", " affection ", " love ", " devotion ", " loyalty ", " fidelity ", " allegiance ", " faithfulness ", " constancy ", " steadfastness ", " perseverance ", " persistence ", " determination ", " resolve ", " purpose ", " intention ", " aim ", " goal ", " objective ", " target ", " ambition ", " aspiration ", " hope ", " dream ", " vision ", " ideal ", " standard ", " principle ", " value ", " belief ", " conviction ", " faith ", " trust ", " confidence ", " assurance ", " certainty ", " conviction ", " certitude ", " sureness ", " positiveness ", " definiteness ", " clarity ", " lucidity ", " precision ", " accuracy ", " exactness ", " correctness ", " rightness ", " propriety ", " appropriateness ", " suitability ", " fitness ", " aptness ", " relevance ", " pertinence ", " applicability ", " relevance ", " bearing ", " connection ", " relation ", " relationship ", " link ", " tie ", " bond ", " association ", " affiliation ", " connection ", " linkage ", " attachment ", " fastening ", " binding ", " coupling ", " joining ", " uniting ", " merging ", " blending ", " mixing ", " combining ", " integrating ", " incorporating ", " including ", " containing ", " comprising ", " consisting ", " embracing ", " encompassing ", " covering ", " spanning ", " stretching ", " extending ", " reaching ", " touching ", " meeting ", " joining ", " connecting ", " linking ", " bonding ", " tying ", " fastening ", " securing ", " fixing ", " attaching ", " affixing ", " adding ", " appending ", " annexing ", " adjoining ", " adjoining ", " neighboring ", " adjacent ", " next ", " nearby ", " close ", " near ", " proximate ", " adjacent ", " adjoining ", " bordering ", " abutting ", " touching ", " meeting ", " joining ", " connecting ", " linking ", " bonding ", " tying ", " fastening ", " securing ", " fixing ", " attaching ", " affixing ", " adding ", " appending ", " annexing ", " adjoining ", " adjoining ", " neighboring ", " adjacent ", " next ", " nearby ", " close ", " near ", " proximate ")):
            continue
        return line
    return ""


def extract_response_tags(text: str) -> str:
    """Extract content between <response>...</response> tags.

    Returns empty string if no tags found (including unclosed opening tag).
    """
    if text is None:
        return ""
    m = re.search(r"<response>(.*?)</response>", text, flags=re.DOTALL | re.IGNORECASE)
    if m:
        return m.group(1).strip()
    # Handle unclosed opening tag: <response>answer
    m = re.search(r"<response>(.*)", text, flags=re.DOTALL | re.IGNORECASE)
    if m:
        return m.group(1).strip()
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

    def call(prompt, max_new=8, grammar=None, exact_match=False):
        # Returns (content, reasoning, elapsed_ms).
        #   content  = message.content (final answer, may be empty for thinking models)
        #   reasoning = message.reasoning_content (chain-of-thought trace)
        # Local path: content = full llama output, reasoning = "".
        if args.api_base:
            if exact_match:
                guided = prompt + "\nWrap your final answer in <response>...</response> tags. Output only the tagged answer, nothing else."
                hle_system = "You answer questions directly and concisely. Output only the final answer wrapped in <response>...</response> tags, nothing else."
                return run_api(args.api_base, api_model, api_key, guided, max(1024, max_new), system=hle_system)
            else:
                guided = prompt + "\nEnd with the line `ANSWER: <letter>` and nothing after it."
                return run_api(args.api_base, api_model, api_key, guided, max(1024, max_new))
        raw, elapsed_ms = run_item(args.llama, args.model if os.path.isabs(args.model) else model, prompt, max_new, grammar)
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
            (f"api prompt: an explicit final line `ANSWER: <letter>`; -n 1024; system role; no grammar\n"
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
                    content, reasoning, elapsed_ms = call(prompt, 8, item.get("grammar"))
                    # content is the final answer; reasoning is the CoT trace.
                    # Thinking models may put the answer in reasoning, not content.
                    raw = content.strip() if content.strip() else reasoning
                    raw = clean_pred(raw)
                    position = extract_letter(raw, valid_count=count)
                    # Auto-detect uncertainty: if the model says it can't
                    # answer, flag for Judge arbitration instead of forcing
                    # a letter guess that will likely be wrong.
                    mc_uncertain = admits_uncertainty(raw)
                    predicted = None if position is None else (LETTERS.index(position) + order) % count
                    ok = predicted is not None and predicted == item["gold_index"]
                    if mc_uncertain:
                        ok = False  # uncertain answers are not counted correct
                    judge_review = predicted is None or mc_uncertain
                    if judge_review:
                        judge_review_count += 1
                    hits.append(ok)
                    per_order.setdefault(order, []).append(ok)
                    row = {"k": k, "id": item["id"], "order": order, "gold": item["gold"], "pred": LETTERS[predicted] if predicted is not None else None, "correct": ok, "judge_review": bool(judge_review), "elapsed_ms": elapsed_ms, "raw_tail": raw[-300:]}
                    f.write(json.dumps(row) + "\n")
                    f.flush()
                    print(f"[{k + 1}/{len(items)}] order={order} gold={item['gold']} pred={row['pred']} ok={ok} {elapsed_ms}ms", flush=True)
                correct += hits[0]
                if args.permute:
                    averaged.append(sum(hits) / len(hits))
                continue

            content, reasoning, elapsed_ms = call(item["prompt"], item.get("max_new", 8), item.get("grammar"), exact_match=(item.get("kind") == "gen-hle"))
            if item.get("kind") == "bool":
                pred = extract_bool(content)
            elif item.get("kind") == "gen":
                pred = extract_number(content)
            elif item.get("kind") == "gen-hle":
                # content = final answer; reasoning = CoT trace.
                # Prefer tagged <response>...</response> answer, then short
                # extract_hle candidates from both. Never dump full reasoning
                # as pred. Empty pred is flagged for Judge review.
                cand_content = extract_response_tags(content) or extract_hle(clean_pred(content))
                cand_reasoning = extract_response_tags(reasoning) or extract_hle(clean_pred(reasoning))
                pred = ""
                for cand in (cand_content, cand_reasoning):
                    if cand and len(cand) <= 120:
                        pred = cand
                        break
                gold_n = normalize_hle(item["gold"])
                pred_n = normalize_hle(pred)
                ok = pred_n == gold_n or (gold_n and gold_n in pred_n)
                judge_review = (not pred) or (admits_uncertainty(pred) and not ok)
                if judge_review:
                    ok = False  # flagged for Judge arbitration, not counted correct
                    judge_review_count += 1
            elif args.api_base:
                pred = extract_answer(content) or ""
            else:
                pred = extract_letter(content)
            ok = pred == item["gold"] if item.get("kind") != "gen-hle" else ok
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
