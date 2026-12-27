"""Single-use offline worker. Input and output are UTF-8 streams, never command arguments."""
from pathlib import Path
import re
import sys

import ctranslate2
import sentencepiece


def translate(text, direction):
    if direction not in ("en_ru", "ru_en"):
        raise ValueError("direction")
    base = Path(sys.executable).parent / direction
    codec = sentencepiece.SentencePieceProcessor(model_file=str(base / "sentencepiece.model"))
    engine = ctranslate2.Translator(
        str(base / "model"), device="cpu", compute_type="int8", inter_threads=1, intra_threads=2
    )

    def sentence(part):
        tokens = codec.encode(part, out_type=str)
        pieces = []
        while tokens:
            # Preserve complete words when breaking long OCR paragraphs.
            end = min(len(tokens), 110)
            while end < len(tokens) and end > 1 and not tokens[end].startswith("▁"):
                end -= 1
            if end == 1 and len(tokens) > 110:
                end = 110
            prediction = engine.translate_batch(
                [tokens[:end]], beam_size=2, max_decoding_length=240, repetition_penalty=1.05
            )[0].hypotheses[0]
            pieces.append("".join(prediction).replace("▁", " ").strip())
            tokens = tokens[end:]
        return " ".join(pieces)

    lines = []
    for line in text.splitlines():
        parts = re.split(r"(?<=[.!?…])\s+", line.strip())
        lines.append(" ".join(sentence(s) for s in parts if s))
    return "\n".join(lines)


if __name__ == "__main__":
    try:
        source = sys.stdin.buffer.read().decode("utf-8")
        sys.stdout.buffer.write(translate(source, sys.argv[1]).encode("utf-8"))
    except Exception:
        sys.exit(1)
