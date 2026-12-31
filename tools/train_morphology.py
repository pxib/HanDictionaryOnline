"""Train, evaluate, dump parity predictions, or run Kotoba's KM01/KM02 morphology taggers."""
import argparse
from collections import Counter
import copy
from hashlib import sha256
import json
import math
from pathlib import Path
import random
import struct
import time

import torch
from torch import nn
from torch.nn import functional as F


ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "target/morph-training"
RESEARCH_DATA = ROOT / "morphology-data"
MODEL = ROOT / "assets/morph-model.bin"

HASHES = {
    "train": "7a64ebfde23f48c334157682ad9bdbbd2d12b3a95d5976dff24788a38b90f734",
    "dev": "1d53dd829cbb5ee1604746b2b2cf282ecf0922e6028dc95f9d19b0634c9625e2",
    "test": "980d24fb9b245880454c088938b8417c13066b169b4f9246a060e2ef8be0c2ac",
    "pud": "a764cab064e087b7cbb4072a8fcf29a12a8dfc131a85858af67ef62078f3d5c4",
    "examples.jsonl": "735eec87e6b57d50b6b066ad74b325c8c097934df79ffbea73b8fffc912f62c3",
    "kyoto.jsonl": "19e6c011587382ba0529a55e5e0252e792e36bf513cde3a85d6a2dee2e49501d",
}

DEFAULT_CONFIG_V2 = {
    "char_dim": 110,
    "script_dim": 16,
    "num_scripts": 13,
    "conv3_dim": 64,
    "conv5_dim": 64,
    "char_hidden": 160,
    "word_dim": 256,
    "word_hidden": 128,
    "lemma_dim": 128,
}

# Tokens whose POS tags were systematically corrupted by KNP projection in kyoto/wiki.
MASKED_PROJECTED_FORMS = frozenset({"の", "や", "か", "私", "および", "あるいは"})

B, I, E, S = range(4)

_SMALL_HIRAGANA = frozenset("ぁぃぅぇぉっゃゅょゎゕゖ")
_SMALL_KATAKANA = frozenset("ァィゥェォッャュョヮヵヶ")
_ITERATION_MARKS = frozenset("々ゝゞヽヾ")
_PROLONGED_MARKS = frozenset("ーｰ")
_KANJI_NUMERALS = frozenset("〇一二三四五六七八九十百千万億兆")
_PUNCTUATION = frozenset("。、．，！？「」『』（）()[]【】〈〉《》・…―：；,.!?:;\"'“”‘’‐-～〜")


def script_v1(c):
    if "ぁ" <= c <= "ゟ":
        return 1
    if "ァ" <= c <= "ヿ" or "ｦ" <= c <= "ﾟ":
        return 2
    if "一" <= c <= "鿿" or c == "々":
        return 3
    if c.isnumeric():
        return 4
    return 5 if c.isalpha() else 6


def script_v2(c):
    if c in _ITERATION_MARKS:
        return 7
    if c in _PROLONGED_MARKS:
        return 5
    if c in _PUNCTUATION:
        return 11
    if c in _SMALL_HIRAGANA:
        return 2
    if "ぁ" <= c <= "ゟ":
        return 1
    if c in _SMALL_KATAKANA or "ｧ" <= c <= "ｯ":
        return 4
    if "ァ" <= c <= "ヿ" or "ｦ" <= c <= "ﾟ":
        return 3
    if c in _KANJI_NUMERALS:
        return 9
    if ("\u4e00" <= c <= "\u9fff") or ("\u3400" <= c <= "\u4dbf"):
        return 6
    if ("0" <= c <= "9") or ("０" <= c <= "９"):
        return 8
    if ("A" <= c <= "Z") or ("a" <= c <= "z") or ("Ａ" <= c <= "Ｚ") or ("ａ" <= c <= "ｚ"):
        return 10
    return 12


def check_sha256(path, expected, normalize_crlf=False):
    raw = path.read_bytes()
    if normalize_crlf:
        raw = raw.replace(b"\r\n", b"\n")
    actual = sha256(raw).hexdigest()
    if actual != expected:
        raise ValueError(f"Hash mismatch for {path}: expected {expected}, got {actual}")
    return raw


def corpus(split):
    if split in ("train", "dev", "test", "gsd", "pud"):
        file = (
            "ja_pud-ud-test.conllu"
            if split == "pud"
            else f"ja_gsd-ud-{'test' if split == 'gsd' else split}.conllu"
        )
        key = "test" if split == "gsd" else split
        raw = check_sha256(DATA / file, HASHES[key])
        sentences = []
        for block in raw.decode("utf8").strip().split("\n\n"):
            words = []
            for line in block.splitlines():
                if line.startswith("#"):
                    continue
                index, form, lemma, pos, *_ = line.split("\t")
                if index.isdecimal():
                    words.append((form, pos, lemma))
            if words:
                sentences.append(words)
        print(split, len(sentences), "sentences,", sum(map(len, sentences)), "words")
        return sentences
    # Local research evaluation splits (used only by --evaluate)
    path = RESEARCH_DATA / f"{split}.jsonl"
    sentences = []
    with path.open(encoding="utf8") as f:
        for line in f:
            row = json.loads(line)
            sentences.append([tuple(t) for t in row["tokens"]])
    print(split, len(sentences), "sentences,", sum(map(len, sentences)), "words")
    return sentences


def load_jsonl_tokens(path, expected_hash, source_name):
    raw = check_sha256(path, expected_hash, normalize_crlf=True)
    rows = []
    for line in raw.decode("utf8").splitlines():
        if not line.strip():
            continue
        item = json.loads(line)
        rows.append((source_name, [tuple(t) for t in item]))
    return rows


def load_research_train():
    manifest = json.loads((RESEARCH_DATA / "manifest.json").read_text("utf8"))
    path = RESEARCH_DATA / "train.jsonl"
    raw = path.read_bytes()
    if sha256(raw).hexdigest() != manifest["splits"]["train"]["sha256"]:
        raise ValueError("Research train.jsonl differs from morphology-data/manifest.json")
    rows = []
    for line in raw.decode("utf8").splitlines():
        if not line.strip():
            continue
        obj = json.loads(line)
        rows.append((obj["source"], [tuple(t) for t in obj["tokens"]]))
    return rows


def edit(form, lemma):
    n = 0
    while n < min(len(form), len(lemma)) and form[n] == lemma[n]:
        n += 1
    return (form[n:], lemma[n:])


def spans(words):
    offset = 0
    for form, pos, lemma in words:
        yield offset, offset + len(form), pos, lemma
        offset += len(form)


def build_vocab(source_rows, extra_char_min=1, gsd_edit_min=2, other_edit_min=5):
    """source_rows: list of (source, [(form, pos, lemma), ...])"""
    all_chars = Counter()
    gsd_chars = set()
    all_edits = Counter()
    gsd_edits = Counter()
    tags = set()
    for src, sent in source_rows:
        for form, pos, lemma in sent:
            tags.add(pos)
            all_chars.update(form)
            if src == "gsd":
                gsd_chars.update(form)
            r = edit(form, lemma)
            all_edits[r] += 1
            if src == "gsd":
                gsd_edits[r] += 1
    chars = sorted(c for c, n in all_chars.items() if c in gsd_chars or n >= extra_char_min)
    kept_edits = [
        r for r, n in all_edits.most_common() if gsd_edits[r] >= gsd_edit_min or n >= other_edit_min
    ]
    if ("", "") not in kept_edits:
        kept_edits.insert(0, ("", ""))
    return {
        "chars": {c: i + 1 for i, c in enumerate(chars)},
        "tags": sorted(tags),
        "edits": kept_edits,
    }


def make_dev_batches(sentences, vocab, batch_size=96, is_v2=True):
    items = sorted(sentences, key=lambda s: sum(len(w[0]) for w in s))
    batches_out = []
    for idx in range(0, len(items), batch_size):
        group = items[idx:idx + batch_size]
        char_rows = []
        lengths = []
        for s in group:
            text = "".join(w[0] for w in s)
            ids = [vocab["chars"].get(c, 0) for c in text]
            scs = [(script_v2(c) if is_v2 else script_v1(c)) for c in text]
            n = len(text)
            rows = []
            for i in range(n):
                if is_v2:
                    sp = 1 if (i > 0 and scs[i] == scs[i - 1]) else 0
                    sn = 1 if (i + 1 < n and scs[i] == scs[i + 1]) else 0
                    rows.append((ids[i], scs[i], sp, sn))
                else:
                    rows.append((ids[i], scs[i]))
            char_rows.append(torch.tensor(rows, dtype=torch.long))
            lengths.append(n)
        x = nn.utils.rnn.pad_sequence(char_rows, batch_first=True)
        batches_out.append((x, torch.tensor(lengths, dtype=torch.long), group))
    return batches_out


def encode_train_batch(group, vocab, tag_ids, rule_ids):
    """Build padded char/script/transition/seg/span/pos/edit tensors for a batch."""
    bsz = len(group)
    char_lens = [sum(len(w[0]) for w in s) for _, s in group]
    word_lens = [len(s) for _, s in group]
    max_c = max(char_lens)
    max_w = max(word_lens)

    x = torch.zeros((bsz, max_c, 4), dtype=torch.long)
    seg_gold = torch.zeros((bsz, max_c), dtype=torch.long)
    span_start = torch.zeros((bsz, max_w), dtype=torch.long)
    span_end = torch.zeros((bsz, max_w), dtype=torch.long)
    pos_gold = torch.full((bsz, max_w), -100, dtype=torch.long)
    edit_gold = torch.full((bsz, max_w), -100, dtype=torch.long)

    chars_map = vocab["chars"]
    for b, (src, sent) in enumerate(group):
        is_projected = src in ("kyoto", "wiki")
        text = "".join(w[0] for w in sent)
        scs = [script_v2(c) for c in text]
        n = len(text)
        for i, c in enumerate(text):
            x[b, i, 0] = chars_map.get(c, 0)
            x[b, i, 1] = scs[i]
            if i > 0 and scs[i] == scs[i - 1]:
                x[b, i, 2] = 1
            if i + 1 < n and scs[i] == scs[i + 1]:
                x[b, i, 3] = 1
        off = 0
        for k, (form, pos, lemma) in enumerate(sent):
            m = len(form)
            if m == 1:
                seg_gold[b, off] = S
            else:
                seg_gold[b, off] = B
                if m > 2:
                    seg_gold[b, off + 1:off + m - 1] = I
                seg_gold[b, off + m - 1] = E
            span_start[b, k] = off
            span_end[b, k] = off + m - 1
            if not (is_projected and form in MASKED_PROJECTED_FORMS):
                pos_gold[b, k] = tag_ids[pos]
            r = edit(form, lemma)
            if r in rule_ids:
                edit_gold[b, k] = rule_ids[r]
            off += m

    return (
        x,
        torch.tensor(char_lens, dtype=torch.long),
        seg_gold,
        span_start,
        span_end,
        torch.tensor(word_lens, dtype=torch.long),
        pos_gold,
        edit_gold,
    )


def make_epoch_batches(rows, vocab, batch_size=96, rng=None):
    """Length-bucketed batching with shuffled buckets and within-bucket noise."""
    if rng is None:
        rng = random
    tag_ids = {t: i for i, t in enumerate(vocab["tags"])}
    rule_ids = {r: i for i, r in enumerate(vocab["edits"])}
    # Sort by length + small random jitter so buckets vary across epochs
    keyed = sorted(
        rows,
        key=lambda item: sum(len(w[0]) for w in item[1]) + rng.randint(-4, 4),
    )
    groups = [keyed[i:i + batch_size] for i in range(0, len(keyed), batch_size)]
    rng.shuffle(groups)
    return [encode_train_batch(g, vocab, tag_ids, rule_ids) for g in groups]


class TaggerV1(nn.Module):
    """Read-only KM01 loader for baseline evaluation."""

    def __init__(self, vocab):
        super().__init__()
        self.char = nn.Embedding(len(vocab["chars"]) + 1, 112)
        self.script = nn.Embedding(7, 16)
        self.layers = nn.ModuleList(
            nn.LSTM(size, 128, batch_first=True) for size in (128, 128, 256, 256)
        )
        self.pos_count = len(vocab["tags"])
        self.head = nn.Linear(256, 4 + self.pos_count + len(vocab["edits"]))
        self.transitions = nn.Parameter(torch.zeros(4, 4))
        self.register_buffer(
            "illegal",
            torch.tensor([
                [-1e4, 0, 0, -1e4],
                [-1e4, 0, 0, -1e4],
                [0, -1e4, -1e4, 0],
                [0, -1e4, -1e4, 0],
            ]),
        )

    @torch.inference_mode()
    def predict(self, x, lengths, vocab):
        chars = x[:, :, 0]
        h = torch.cat([self.char(chars), self.script(x[:, :, 1])], dim=2)
        positions = torch.arange(x.size(1))
        reverse = (lengths[:, None] - 1 - positions).clamp(min=0)
        rows = torch.arange(len(x))[:, None]
        for layer in (0, 2):
            left, _ = self.layers[layer](h)
            right, _ = self.layers[layer + 1](h[rows, reverse])
            h = torch.cat([left, right[rows, reverse]], dim=2)
        out = self.head(h)
        emissions = out[:, :, :4].clone()
        emissions[:, 0, I:E + 1] -= 1e4
        emissions[rows[:, 0], lengths - 1, B:I + 1] -= 1e4
        trans = self.transitions + self.illegal
        scores = emissions[:, 0]
        back = []
        for t in range(1, x.size(1)):
            best, prev = (scores.unsqueeze(2) + trans).max(1)
            scores = torch.where((t < lengths)[:, None], best + emissions[:, t], scores)
            back.append(prev.tolist())
        results = []
        for i, last in enumerate(scores.argmax(1).tolist()):
            n = int(lengths[i])
            path = [last]
            for t in reversed(range(n - 1)):
                path.append(back[t][i][path[-1]])
            path.reverse()
            spans_out = []
            start = 0
            for end, tag in enumerate(path, 1):
                if tag in (E, S):
                    pos_i = int(out[i, end - 1, 4:4 + self.pos_count].argmax())
                    rule_i = int(out[i, end - 1, 4 + self.pos_count:].argmax())
                    spans_out.append((start, end, pos_i, rule_i))
                    start = end
            results.append(spans_out)
        return results


class TaggerV2(nn.Module):
    """KM02: Multi-scale Conv1d + Residual Char BiLSTM + BIES CRF + Span Encoder
    + Residual Word BiLSTM + Partial-Label POS CRF + POS-conditioned Lemma Head.
    """

    def __init__(self, vocab, config=None, dropout=0.20):
        super().__init__()
        cfg = dict(DEFAULT_CONFIG_V2 if config is None else config)
        self.config = cfg
        self.char_dim = cfg["char_dim"]
        self.script_dim = cfg["script_dim"]
        self.num_scripts = cfg["num_scripts"]
        self.conv3_dim = cfg["conv3_dim"]
        self.conv5_dim = cfg["conv5_dim"]
        self.char_hidden = cfg["char_hidden"]
        self.word_dim = cfg["word_dim"]
        self.word_hidden = cfg["word_hidden"]
        self.lemma_dim = cfg["lemma_dim"]
        self.in_dim = self.char_dim + self.script_dim + 2
        self.conv_out = self.conv3_dim + self.conv5_dim
        self.char_out = 2 * self.char_hidden
        self.word_out = 2 * self.word_hidden
        self.pos_count = len(vocab["tags"])
        self.edit_count = len(vocab["edits"])
        assert self.conv_out == self.in_dim
        assert self.word_out == self.word_dim

        self.char_emb = nn.Embedding(len(vocab["chars"]) + 1, self.char_dim)
        self.script_emb = nn.Embedding(self.num_scripts, self.script_dim)
        self.conv3 = nn.Conv1d(self.in_dim, self.conv3_dim, kernel_size=3, padding=1)
        self.conv5 = nn.Conv1d(self.in_dim, self.conv5_dim, kernel_size=5, padding=2)
        self.ln_conv = nn.LayerNorm(self.in_dim, eps=1e-5)

        self.char_lstm = nn.ModuleList([
            nn.LSTM(self.in_dim, self.char_hidden, batch_first=True),
            nn.LSTM(self.in_dim, self.char_hidden, batch_first=True),
            nn.LSTM(self.char_out, self.char_hidden, batch_first=True),
            nn.LSTM(self.char_out, self.char_hidden, batch_first=True),
        ])
        self.ln_char = nn.LayerNorm(self.char_out, eps=1e-5)
        self.seg_head = nn.Linear(self.char_out, 4)
        self.seg_transitions = nn.Parameter(torch.zeros(4, 4))

        self.span_proj = nn.Linear(3 * self.char_out, self.word_dim)
        self.ln_span = nn.LayerNorm(self.word_dim, eps=1e-5)

        self.word_lstm = nn.ModuleList([
            nn.LSTM(self.word_dim, self.word_hidden, batch_first=True),
            nn.LSTM(self.word_dim, self.word_hidden, batch_first=True),
        ])
        self.ln_word = nn.LayerNorm(self.word_dim, eps=1e-5)

        self.pos_head = nn.Linear(self.word_out, self.pos_count)
        self.pos_start = nn.Parameter(torch.zeros(self.pos_count))
        self.pos_end = nn.Parameter(torch.zeros(self.pos_count))
        self.pos_trans = nn.Parameter(torch.zeros(self.pos_count, self.pos_count))

        self.lemma_fc1 = nn.Linear(self.word_out + self.pos_count, self.lemma_dim)
        self.lemma_fc2 = nn.Linear(self.lemma_dim, self.edit_count)

        self.drop = nn.Dropout(dropout)
        self.register_buffer(
            "illegal",
            torch.tensor([
                [-1e4, 0.0, 0.0, -1e4],
                [-1e4, 0.0, 0.0, -1e4],
                [0.0, -1e4, -1e4, 0.0],
                [0.0, -1e4, -1e4, 0.0],
            ]),
        )

    def encode_chars(self, x, lengths):
        chars = x[:, :, 0]
        if self.training:
            chars = chars.masked_fill(torch.rand_like(chars, dtype=torch.float32) < 0.04, 0)
        trans_feat = x[:, :, 2:4].to(torch.float32)
        emb = torch.cat([self.char_emb(chars), self.script_emb(x[:, :, 1]), trans_feat], dim=2)
        c_mask = (torch.arange(x.size(1), device=x.device)[None, :] < lengths[:, None]).unsqueeze(-1)
        emb_m = emb.masked_fill(~c_mask, 0.0)

        xc = self.drop(emb_m).transpose(1, 2)
        c3 = self.conv3(xc)
        c5 = self.conv5(xc)
        conv_act = F.silu(torch.cat([c3, c5], dim=1).transpose(1, 2))
        x_in = self.ln_conv(emb_m + self.drop(conv_act))

        positions = torch.arange(x.size(1), device=x.device)
        reverse = (lengths[:, None] - 1 - positions).clamp(min=0)
        rows = torch.arange(x.size(0), device=x.device)[:, None]

        d1 = self.drop(x_in)
        l1, _ = self.char_lstm[0](d1)
        r1, _ = self.char_lstm[1](d1[rows, reverse])
        h1 = torch.cat([l1, r1[rows, reverse]], dim=2)

        d2 = self.drop(h1)
        l2, _ = self.char_lstm[2](d2)
        r2, _ = self.char_lstm[3](d2[rows, reverse])
        h2 = torch.cat([l2, r2[rows, reverse]], dim=2)

        h = self.ln_char(h1 + self.drop(h2))
        seg_logits = self.seg_head(h)
        seg_logits = seg_logits.clone()
        seg_logits[:, 0, I:E + 1] -= 1e4
        seg_logits[rows[:, 0], lengths - 1, B:I + 1] -= 1e4
        return h, seg_logits

    def encode_words(self, h, span_start, span_end, word_lengths):
        bsz, max_w = span_start.shape
        device = h.device
        rows = torch.arange(bsz, device=device)[:, None]
        h_start = h[rows, span_start]
        h_end = h[rows, span_end]

        # Vectorized inclusive span mean using prefix sums
        zero = torch.zeros((bsz, 1, h.size(2)), device=device, dtype=h.dtype)
        csum = torch.cat([zero, h.cumsum(dim=1)], dim=1)
        span_sum = csum[rows, span_end + 1] - csum[rows, span_start]
        span_len = (span_end - span_start + 1).clamp(min=1).unsqueeze(-1).to(h.dtype)
        h_mean = span_sum / span_len

        span_feat = torch.cat([h_start, h_end, h_mean], dim=2)
        w = self.ln_span(F.silu(self.span_proj(self.drop(span_feat))))

        positions = torch.arange(max_w, device=device)
        reverse = (word_lengths[:, None] - 1 - positions).clamp(min=0)
        dw = self.drop(w)
        lw, _ = self.word_lstm[0](dw)
        rw, _ = self.word_lstm[1](dw[rows, reverse])
        u = self.ln_word(w + self.drop(torch.cat([lw, rw[rows, reverse]], dim=2)))

        pos_logits = self.pos_head(self.drop(u))
        pos_probs = F.softmax(pos_logits, dim=-1)
        lemma_in = torch.cat([u, pos_probs], dim=-1)
        lemma_h = F.silu(self.lemma_fc1(self.drop(lemma_in)))
        lemma_logits = self.lemma_fc2(lemma_h)
        return pos_logits, lemma_logits

    def compute_loss(self, batch):
        x, c_lens, seg_gold, s_start, s_end, w_lens, pos_gold, edit_gold = batch
        h, seg_logits = self.encode_chars(x, c_lens)

        # 1. Segmentation BIES CRF NLL
        c_mask = torch.arange(x.size(1), device=x.device)[None, :] < c_lens[:, None]
        seg_trans = self.seg_transitions + self.illegal
        scores = seg_logits.gather(2, seg_gold.unsqueeze(-1)).squeeze(-1)
        edges = seg_trans[seg_gold[:, :-1], seg_gold[:, 1:]]
        seg_gold_score = scores[c_mask].sum() + edges[c_mask[:, 1:]].sum()
        alpha = seg_logits[:, 0]
        for t in range(1, x.size(1)):
            step = torch.logsumexp(alpha.unsqueeze(2) + seg_trans, dim=1) + seg_logits[:, t]
            alpha = torch.where(c_mask[:, t, None], step, alpha)
        seg_loss = (alpha.logsumexp(dim=1).sum() - seg_gold_score) / c_mask.sum()

        # 2. Word-level POS partial-label CRF NLL
        pos_logits, lemma_logits = self.encode_words(h, s_start, s_end, w_lens)
        max_w = pos_logits.size(1)
        w_mask = torch.arange(max_w, device=x.device)[None, :] < w_lens[:, None]

        # Denominator log Z
        z_alpha = self.pos_start.unsqueeze(0) + pos_logits[:, 0]
        for t in range(1, max_w):
            step = torch.logsumexp(z_alpha.unsqueeze(2) + self.pos_trans, dim=1) + pos_logits[:, t]
            z_alpha = torch.where(w_mask[:, t, None], step, z_alpha)
        log_z = torch.logsumexp(z_alpha + self.pos_end.unsqueeze(0), dim=1)

        # Numerator log sum over sequences consistent with observed labels (pos_gold != -100)
        tag_idx = torch.arange(self.pos_count, device=x.device)[None, None, :]
        has_gold = (pos_gold >= 0) & w_mask
        invalid = has_gold.unsqueeze(-1) & (tag_idx != pos_gold.clamp(min=0).unsqueeze(-1))
        pos_emit_num = pos_logits.masked_fill(invalid, -1e4)
        n_alpha = self.pos_start.unsqueeze(0) + pos_emit_num[:, 0]
        for t in range(1, max_w):
            step = torch.logsumexp(n_alpha.unsqueeze(2) + self.pos_trans, dim=1) + pos_emit_num[:, t]
            n_alpha = torch.where(w_mask[:, t, None], step, n_alpha)
        log_num = torch.logsumexp(n_alpha + self.pos_end.unsqueeze(0), dim=1)
        pos_loss = (log_z - log_num).sum() / w_mask.sum()

        # 3. Lemma edit cross-entropy
        lemma_loss = F.cross_entropy(
            lemma_logits.reshape(-1, self.edit_count),
            edit_gold.reshape(-1),
            ignore_index=-100,
        )
        return seg_loss + pos_loss + 0.6 * lemma_loss

    @torch.inference_mode()
    def predict(self, x, lengths, vocab):
        h, seg_logits = self.encode_chars(x, lengths)
        trans = self.seg_transitions + self.illegal
        scores = seg_logits[:, 0]
        back = []
        for t in range(1, x.size(1)):
            best, prev = (scores.unsqueeze(2) + trans).max(dim=1)
            scores = torch.where((t < lengths)[:, None], best + seg_logits[:, t], scores)
            back.append(prev.tolist())

        # Decode BIES spans for every sentence
        batch_spans = []
        bsz = x.size(0)
        for i, last in enumerate(scores.argmax(dim=1).tolist()):
            n = int(lengths[i])
            path = [last]
            for t in reversed(range(n - 1)):
                path.append(back[t][i][path[-1]])
            path.reverse()
            ws = []
            start = 0
            for end, tag in enumerate(path, 1):
                if tag in (E, S):
                    ws.append((start, end - 1))
                    start = end
            assert start == n
            batch_spans.append(ws)

        max_w = max(len(ws) for ws in batch_spans)
        s_start = torch.zeros((bsz, max_w), dtype=torch.long, device=x.device)
        s_end = torch.zeros((bsz, max_w), dtype=torch.long, device=x.device)
        w_lens = torch.tensor([len(ws) for ws in batch_spans], dtype=torch.long, device=x.device)
        for i, ws in enumerate(batch_spans):
            for k, (a, b) in enumerate(ws):
                s_start[i, k] = a
                s_end[i, k] = b

        pos_logits, lemma_logits = self.encode_words(h, s_start, s_end, w_lens)

        # Exact Viterbi for POS CRF
        p_scores = self.pos_start.unsqueeze(0) + pos_logits[:, 0]
        p_back = []
        for t in range(1, max_w):
            best, prev = (p_scores.unsqueeze(2) + self.pos_trans).max(dim=1)
            p_scores = torch.where((t < w_lens)[:, None], best + pos_logits[:, t], p_scores)
            p_back.append(prev.tolist())
        p_last = (p_scores + self.pos_end.unsqueeze(0)).argmax(dim=1).tolist()

        results = []
        for i, ws in enumerate(batch_spans):
            m = len(ws)
            p_path = [p_last[i]]
            for t in reversed(range(m - 1)):
                p_path.append(p_back[t][i][p_path[-1]])
            p_path.reverse()
            l_logits_i = lemma_logits[i, :m].tolist()
            results.append([
                (a, b + 1, p_path[k], l_logits_i[k])
                for k, (a, b) in enumerate(ws)
            ])
        return results


def pick_edit(form, logits_row, edits):
    best_i = 0
    best_score = float("-inf")
    for r_idx, (old, _new) in enumerate(edits):
        score = logits_row[r_idx]
        if score > best_score and (not old or form.endswith(old)):
            best_score = score
            best_i = r_idx
    old, new = edits[best_i]
    return form.removesuffix(old) + new if form.endswith(old) else form


def decode_v2(text, pred_spans, vocab):
    edits = vocab["edits"]
    tags = vocab["tags"]
    out = []
    for a, b, pos_i, logits_row in pred_spans:
        form = text[a:b]
        lemma = pick_edit(form, logits_row, edits)
        out.append((form, tags[pos_i], lemma))
    return out


def decode_v1(text, pred_spans, vocab):
    edits = vocab["edits"]
    tags = vocab["tags"]
    out = []
    for a, b, pos_i, rule_i in pred_spans:
        form = text[a:b]
        old, new = edits[rule_i]
        lemma = form.removesuffix(old) + new if form.endswith(old) else form
        out.append((form, tags[pos_i], lemma))
    return out


@torch.inference_mode()
def evaluate_model(model, data, vocab, is_v2=True):
    was_training = model.training
    model.eval()
    hits = [0, 0, 0, 0]
    gold = 0
    predicted = 0
    for x, lengths, sentences in data:
        preds = model.predict(x, lengths, vocab)
        for sent, pred in zip(sentences, preds, strict=True):
            text = "".join(w[0] for w in sent)
            expected = {(a, b): (p, l) for a, b, p, l in spans(sent)}
            gold += len(expected)
            words = decode_v2(text, pred, vocab) if is_v2 else decode_v1(text, pred, vocab)
            for a, b, p, l in spans(words):
                predicted += 1
                if (a, b) in expected:
                    gp, gl = expected[(a, b)]
                    hits[0] += 1
                    hits[1] += (gp == p)
                    hits[2] += (gl == l)
                    hits[3] += (gp == p and gl == l)
    if was_training:
        model.train()
    rates = [2.0 * n / (gold + predicted) for n in hits]
    print(
        f"gold={gold} predicted={predicted} hits={hits} F1",
        *(f"{k}={v:.4%}" for k, v in zip(("span", "+POS", "+lemma", "+both"), rates)),
    )
    return rates


def save_v2(path, model, vocab, epoch):
    """Save KM02: f32 1D vectors/transitions/norms + f16 2D/3D weight matrices."""
    meta = json.dumps(
        {
            "chars": vocab["chars"],
            "tags": vocab["tags"],
            "edits": vocab["edits"],
            "epoch": epoch,
            "config": model.config,
        },
        ensure_ascii=False,
    ).encode("utf8")

    vec_parts = [
        model.seg_transitions.detach().reshape(-1),
        model.pos_start.detach().reshape(-1),
        model.pos_end.detach().reshape(-1),
        model.pos_trans.detach().reshape(-1),
        model.conv3.bias.detach().reshape(-1),
        model.conv5.bias.detach().reshape(-1),
    ]
    for lstm in model.char_lstm:
        vec_parts.append((lstm.bias_ih_l0 + lstm.bias_hh_l0).detach().reshape(-1))
    vec_parts.extend([
        model.seg_head.bias.detach().reshape(-1),
        model.span_proj.bias.detach().reshape(-1),
    ])
    for lstm in model.word_lstm:
        vec_parts.append((lstm.bias_ih_l0 + lstm.bias_hh_l0).detach().reshape(-1))
    vec_parts.extend([
        model.pos_head.bias.detach().reshape(-1),
        model.lemma_fc1.bias.detach().reshape(-1),
        model.lemma_fc2.bias.detach().reshape(-1),
        model.ln_conv.weight.detach().reshape(-1),
        model.ln_conv.bias.detach().reshape(-1),
        model.ln_char.weight.detach().reshape(-1),
        model.ln_char.bias.detach().reshape(-1),
        model.ln_span.weight.detach().reshape(-1),
        model.ln_span.bias.detach().reshape(-1),
        model.ln_word.weight.detach().reshape(-1),
        model.ln_word.bias.detach().reshape(-1),
    ])

    mat_parts = [
        model.char_emb.weight.detach(),
        model.script_emb.weight.detach(),
        model.conv3.weight.detach().permute(2, 1, 0).contiguous(),
        model.conv5.weight.detach().permute(2, 1, 0).contiguous(),
    ]
    for lstm in model.char_lstm:
        mat_parts.append(lstm.weight_ih_l0.detach().T.contiguous())
        mat_parts.append(lstm.weight_hh_l0.detach().T.contiguous())
    mat_parts.append(model.seg_head.weight.detach().T.contiguous())
    mat_parts.append(model.span_proj.weight.detach().T.contiguous())
    for lstm in model.word_lstm:
        mat_parts.append(lstm.weight_ih_l0.detach().T.contiguous())
        mat_parts.append(lstm.weight_hh_l0.detach().T.contiguous())
    mat_parts.append(model.pos_head.weight.detach().T.contiguous())
    mat_parts.append(model.lemma_fc1.weight.detach().T.contiguous())
    mat_parts.append(model.lemma_fc2.weight.detach().T.contiguous())

    temporary = path.with_suffix(path.suffix + ".tmp")
    temporary.parent.mkdir(parents=True, exist_ok=True)
    with temporary.open("wb") as f:
        f.write(struct.pack("<4sI", b"KM02", len(meta)))
        f.write(meta)
        for t in vec_parts:
            f.write(t.cpu().numpy().astype("<f4", copy=False).tobytes())
        for t in mat_parts:
            half = t.cpu().to(torch.float16)
            if not torch.isfinite(half).all():
                raise ValueError("Non-finite fp16 weight encountered while saving KM02")
            f.write(half.numpy().astype("<f2", copy=False).tobytes())
    temporary.replace(path)


@torch.no_grad()
def load_any(path):
    with path.open("rb") as f:
        magic, size = struct.unpack("<4sI", f.read(8))
        meta = json.loads(f.read(size).decode("utf8"))
        vocab = {
            "chars": meta["chars"],
            "tags": meta["tags"],
            "edits": [tuple(e) for e in meta["edits"]],
            "epoch": meta.get("epoch"),
        }
        if magic == b"KM01":
            model = TaggerV1(vocab)
            for name, param in model.named_parameters():
                target = param.T if ("weight_" in name or name == "head.weight") else param
                data = torch.frombuffer(bytearray(f.read(target.numel() * 4)), dtype=torch.float32)
                target.copy_(data.view(target.shape))
            if f.read(1):
                raise ValueError("Unexpected trailing bytes in KM01")
            return model.eval(), vocab, False
        if magic != b"KM02":
            raise ValueError(f"Unknown morphology model magic: {magic!r}")
        vocab["config"] = meta["config"]
        model = TaggerV2(vocab, config=meta["config"], dropout=0.0)

        def read_f32(tensor):
            raw = f.read(tensor.numel() * 4)
            if len(raw) != tensor.numel() * 4:
                raise ValueError("Truncated f32 payload in KM02")
            tensor.copy_(torch.frombuffer(bytearray(raw), dtype=torch.float32).view(tensor.shape))

        def read_f16(shape):
            count = math.prod(shape)
            raw = f.read(count * 2)
            if len(raw) != count * 2:
                raise ValueError("Truncated f16 payload in KM02")
            return torch.frombuffer(bytearray(raw), dtype=torch.float16).to(torch.float32).view(shape)

        read_f32(model.seg_transitions)
        read_f32(model.pos_start)
        read_f32(model.pos_end)
        read_f32(model.pos_trans)
        read_f32(model.conv3.bias)
        read_f32(model.conv5.bias)
        for lstm in model.char_lstm:
            read_f32(lstm.bias_ih_l0)
            lstm.bias_hh_l0.zero_()
        read_f32(model.seg_head.bias)
        read_f32(model.span_proj.bias)
        for lstm in model.word_lstm:
            read_f32(lstm.bias_ih_l0)
            lstm.bias_hh_l0.zero_()
        read_f32(model.pos_head.bias)
        read_f32(model.lemma_fc1.bias)
        read_f32(model.lemma_fc2.bias)
        read_f32(model.ln_conv.weight)
        read_f32(model.ln_conv.bias)
        read_f32(model.ln_char.weight)
        read_f32(model.ln_char.bias)
        read_f32(model.ln_span.weight)
        read_f32(model.ln_span.bias)
        read_f32(model.ln_word.weight)
        read_f32(model.ln_word.bias)

        model.char_emb.weight.copy_(read_f16(model.char_emb.weight.shape))
        model.script_emb.weight.copy_(read_f16(model.script_emb.weight.shape))
        c3 = read_f16((3, model.in_dim, model.conv3_dim))
        model.conv3.weight.copy_(c3.permute(2, 1, 0))
        c5 = read_f16((5, model.in_dim, model.conv5_dim))
        model.conv5.weight.copy_(c5.permute(2, 1, 0))
        for lstm in model.char_lstm:
            ih = read_f16((lstm.input_size, 4 * lstm.hidden_size))
            hh = read_f16((lstm.hidden_size, 4 * lstm.hidden_size))
            lstm.weight_ih_l0.copy_(ih.T)
            lstm.weight_hh_l0.copy_(hh.T)
        model.seg_head.weight.copy_(read_f16((model.char_out, 4)).T)
        model.span_proj.weight.copy_(read_f16((3 * model.char_out, model.word_dim)).T)
        for lstm in model.word_lstm:
            ih = read_f16((lstm.input_size, 4 * lstm.hidden_size))
            hh = read_f16((lstm.hidden_size, 4 * lstm.hidden_size))
            lstm.weight_ih_l0.copy_(ih.T)
            lstm.weight_hh_l0.copy_(hh.T)
        model.pos_head.weight.copy_(read_f16((model.word_out, model.pos_count)).T)
        model.lemma_fc1.weight.copy_(read_f16((model.word_out + model.pos_count, model.lemma_dim)).T)
        model.lemma_fc2.weight.copy_(read_f16((model.lemma_dim, model.edit_count)).T)

        if f.read(1):
            raise ValueError("Unexpected trailing bytes in KM02")
        return model.eval(), vocab, True


class EMA:
    def __init__(self, model):
        self.shadow = {k: v.detach().clone() for k, v in model.state_dict().items()}
        self.step = 0

    @torch.no_grad()
    def update(self, model):
        self.step += 1
        decay = min(0.997, (1.0 + self.step) / (10.0 + self.step))
        for k, v in model.state_dict().items():
            if v.dtype.is_floating_point:
                self.shadow[k].mul_(decay).add_(v.detach(), alpha=1.0 - decay)
            else:
                self.shadow[k].copy_(v)

    @torch.no_grad()
    def swap_in(self, model):
        backup = {k: v.detach().clone() for k, v in model.state_dict().items()}
        model.load_state_dict(self.shadow)
        return backup

    @torch.no_grad()
    def restore(self, model, backup):
        model.load_state_dict(backup)


def run_training(
    out_path,
    vocab,
    dev_batches,
    phase_fn,
    total_epochs,
    base_lr=0.003,
    min_lr=0.0003,
    warmup_ratio=0.06,
    weight_decay=0.01,
    seed=42,
    dropout=0.20,
    phase1_epochs=None,
    refine_lr=0.0006,
    refine_min_lr=0.0001,
):
    torch.manual_seed(seed)
    random.seed(seed)
    rng = random.Random(seed)
    if phase1_epochs is None:
        phase1_epochs = total_epochs

    model = TaggerV2(vocab, dropout=dropout)
    n_params = sum(p.numel() for p in model.parameters())
    print(
        f"KM02 chars={len(vocab['chars'])} tags={len(vocab['tags'])} edits={len(vocab['edits'])} "
        f"params={n_params}"
    )

    optimizer = torch.optim.AdamW(model.parameters(), lr=base_lr, weight_decay=weight_decay)
    ema = EMA(model)

    # Pre-count steps for phase 1 cosine schedule with warmup
    est_p1_batches = len(phase_fn(1, rng))
    p1_total_steps = max(1, phase1_epochs * est_p1_batches)
    warmup_steps = max(1, int(warmup_ratio * p1_total_steps))
    p1_step = 0

    best_score = -1.0
    best_desc = ""
    best_epoch = 0

    for epoch in range(1, total_epochs + 1):
        start = time.monotonic()
        epoch_batches = phase_fn(epoch, rng)
        in_refine = epoch > phase1_epochs
        refine_len = max(1, total_epochs - phase1_epochs)
        model.train()
        total_loss = 0.0
        for step_idx, batch in enumerate(epoch_batches):
            if not in_refine:
                p1_step += 1
                if p1_step <= warmup_steps:
                    lr = base_lr * (p1_step / warmup_steps)
                else:
                    prog = min(1.0, (p1_step - warmup_steps) / max(1, p1_total_steps - warmup_steps))
                    lr = min_lr + 0.5 * (base_lr - min_lr) * (1.0 + math.cos(math.pi * prog))
            else:
                r_step = (epoch - phase1_epochs - 1) + step_idx / max(1, len(epoch_batches))
                prog = min(1.0, r_step / refine_len)
                lr = refine_min_lr + 0.5 * (refine_lr - refine_min_lr) * (1.0 + math.cos(math.pi * prog))
            for pg in optimizer.param_groups:
                pg["lr"] = lr

            optimizer.zero_grad(set_to_none=True)
            loss = model.compute_loss(batch)
            if not torch.isfinite(loss):
                raise RuntimeError(f"Non-finite loss {loss.item()} at epoch {epoch} step {step_idx}")
            loss.backward()
            nn.utils.clip_grad_norm_(model.parameters(), 3.0, error_if_nonfinite=True)
            optimizer.step()
            ema.update(model)
            total_loss += float(loss.item())

        elapsed = time.monotonic() - start
        avg_loss = total_loss / max(1, len(epoch_batches))
        phase_tag = "refine" if in_refine else "train"
        print(
            f"epoch={epoch}/{total_epochs} [{phase_tag}] {elapsed:.1f}s "
            f"batches={len(epoch_batches)} lr={lr:.5f} loss={avg_loss:.4f} raw:",
            end=" ",
        )
        raw_rates = evaluate_model(model, dev_batches, vocab, is_v2=True)
        if raw_rates[-1] > best_score:
            best_score = raw_rates[-1]
            best_epoch = epoch
            best_desc = f"epoch {epoch} raw"
            save_v2(out_path, model, vocab, epoch)

        # Also evaluate EMA starting from epoch 3
        if epoch >= 3:
            backup = ema.swap_in(model)
            print(f"  ema:", end=" ")
            ema_rates = evaluate_model(model, dev_batches, vocab, is_v2=True)
            if ema_rates[-1] > best_score:
                best_score = ema_rates[-1]
                best_epoch = epoch
                best_desc = f"epoch {epoch} ema"
                save_v2(out_path, model, vocab, epoch)
            ema.restore(model, backup)

    size_mb = out_path.stat().st_size / (1024 * 1024)
    print(f"Selected {best_desc} (dev joint F1={best_score:.4%}) -> {out_path} ({size_mb:.2f} MiB)")

    # Re-evaluate the saved fp16-quantized checkpoint to confirm quantized dev F1
    loaded, l_vocab, is_v2 = load_any(out_path)
    print("Saved fp16 checkpoint dev:", end=" ")
    evaluate_model(loaded, dev_batches, l_vocab, is_v2=is_v2)


def train_gsd(out_path, epochs):
    gsd = [("gsd", s) for s in corpus("train")]
    vocab = build_vocab(gsd, extra_char_min=1, gsd_edit_min=3, other_edit_min=999999)
    dev_batches = make_dev_batches(corpus("dev"), vocab)
    print(f"GSD-only training: {len(gsd)} rows, {epochs} epochs")

    def phase_fn(_epoch, rng):
        return make_epoch_batches(gsd, vocab, batch_size=96, rng=rng)

    run_training(
        out_path,
        vocab,
        dev_batches,
        phase_fn,
        total_epochs=epochs,
        base_lr=0.003,
        min_lr=0.0002,
        warmup_ratio=0.08,
        weight_decay=0.01,
        dropout=0.20,
        phase1_epochs=epochs,
    )


def train_bundled(out_path):
    gsd = [("gsd", s) for s in corpus("train")]
    kyoto = load_jsonl_tokens(DATA / "kyoto.jsonl", HASHES["kyoto.jsonl"], "kyoto")
    examples = load_jsonl_tokens(DATA / "examples.jsonl", HASHES["examples.jsonl"], "examples")
    all_rows = gsd + kyoto + examples
    print(
        f"Bundled training: gsd={len(gsd)} kyoto={len(kyoto)} examples={len(examples)} "
        f"total={len(all_rows)}"
    )
    vocab = build_vocab(all_rows, extra_char_min=3, gsd_edit_min=2, other_edit_min=5)
    dev_batches = make_dev_batches(corpus("dev"), vocab)

    p1_epochs = 10
    r_epochs = 4
    extras = kyoto + examples

    def phase_fn(epoch, rng):
        if epoch <= p1_epochs:
            rows = gsd * 3 + kyoto + examples
        else:
            k = max(1, int(0.15 * len(extras)))
            rows = gsd + rng.sample(extras, k)
        return make_epoch_batches(rows, vocab, batch_size=96, rng=rng)

    run_training(
        out_path,
        vocab,
        dev_batches,
        phase_fn,
        total_epochs=p1_epochs + r_epochs,
        base_lr=0.003,
        min_lr=0.0003,
        warmup_ratio=0.06,
        weight_decay=0.01,
        dropout=0.20,
        phase1_epochs=p1_epochs,
        refine_lr=0.0006,
        refine_min_lr=0.0001,
    )


def train_research(out_path):
    rows = load_research_train()
    by_src = {}
    for src, sent in rows:
        by_src.setdefault(src, []).append((src, sent))
    print("Research training sources:", {k: len(v) for k, v in sorted(by_src.items())})
    vocab = build_vocab(rows, extra_char_min=1, gsd_edit_min=2, other_edit_min=5)
    dev_batches = make_dev_batches(corpus("dev"), vocab)

    p1_epochs = 7
    r_epochs = 4
    gsd_rows = by_src["gsd"]
    sokki_rows = by_src["sokki"]
    aozora_rows = by_src["aozora"]
    other_sources = [k for k in sorted(by_src) if k != "gsd"]

    def phase_fn(epoch, rng):
        if epoch <= p1_epochs:
            selected = list(rows) + gsd_rows * 2 + sokki_rows + aozora_rows
        else:
            selected = list(gsd_rows)
            for s in other_sources:
                pool = by_src[s]
                k = max(1, int(0.20 * len(pool)))
                selected.extend(rng.sample(pool, k))
        return make_epoch_batches(selected, vocab, batch_size=96, rng=rng)

    run_training(
        out_path,
        vocab,
        dev_batches,
        phase_fn,
        total_epochs=p1_epochs + r_epochs,
        base_lr=0.003,
        min_lr=0.0003,
        warmup_ratio=0.06,
        weight_decay=0.01,
        dropout=0.20,
        phase1_epochs=p1_epochs,
        refine_lr=0.0006,
        refine_min_lr=0.0001,
    )


def dump_dev(model_path, out_tsv):
    model, vocab, is_v2 = load_any(model_path)
    dev = corpus("dev")
    lines = []
    for sent in dev:
        text = "".join(w[0] for w in sent)
        ids = [vocab["chars"].get(c, 0) for c in text]
        scs = [(script_v2(c) if is_v2 else script_v1(c)) for c in text]
        n = len(text)
        rows = []
        for i in range(n):
            if is_v2:
                sp = 1 if (i > 0 and scs[i] == scs[i - 1]) else 0
                sn = 1 if (i + 1 < n and scs[i] == scs[i + 1]) else 0
                rows.append((ids[i], scs[i], sp, sn))
            else:
                rows.append((ids[i], scs[i]))
        x = torch.tensor([rows], dtype=torch.long)
        pred = model.predict(x, torch.tensor([n], dtype=torch.long), vocab)[0]
        words = decode_v2(text, pred, vocab) if is_v2 else decode_v1(text, pred, vocab)
        lines.append("\t".join(f"{f}\x1f{p}\x1f{l}" for f, p, l in words))
    out_tsv.parent.mkdir(parents=True, exist_ok=True)
    out_tsv.write_text("\n".join(lines) + "\n", encoding="utf8")
    print(f"Wrote {len(lines)} dev predictions to {out_tsv}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", type=Path, default=MODEL)
    parser.add_argument("--epochs", type=int, default=15)
    parser.add_argument("--threads", type=int, default=8)
    parser.add_argument("--out-tsv", type=Path, default=DATA / "dev-python.tsv")
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--train", action="store_true", help="GSD-only KM02 ablation")
    action.add_argument("--train-bundled", action="store_true", help="Train clean bundled KM02 (GSD+KWDLC+examples)")
    action.add_argument("--train-research", action="store_true", help="Train local research KM02 (100k train.jsonl)")
    action.add_argument("--evaluate", choices=["dev", "gsd", "pud", "colloquial", "dialectal", "historical"])
    action.add_argument("--dump-dev", action="store_true", help="Dump Python dev predictions for Rust parity check")
    args = parser.parse_args()

    torch.set_num_threads(args.threads)
    if args.train:
        train_gsd(args.model, args.epochs)
    elif args.train_bundled:
        train_bundled(args.model)
    elif args.train_research:
        train_research(args.model)
    elif args.evaluate:
        model, vocab, is_v2 = load_any(args.model)
        sents = corpus(args.evaluate)
        data = make_dev_batches(sents, vocab, is_v2=is_v2)
        t0 = time.monotonic()
        evaluate_model(model, data, vocab, is_v2=is_v2)
        print(f"Eval elapsed: {time.monotonic() - t0:.2f}s")
    elif args.dump_dev:
        dump_dev(args.model, args.out_tsv)


if __name__ == "__main__":
    main()
