"""Shared lexical masking helpers for source checkers."""

from __future__ import annotations


def mask_comments_and_strings(text: str) -> str:  # noqa: PLR0912, PLR0915
    """Replace comments and string literals with spaces, preserving newlines."""
    out = list(text)
    length = len(text)

    def blank(start: int, end: int) -> None:
        for index in range(start, min(end, length)):
            if out[index] != "\n":
                out[index] = " "

    index = 0
    while index < length:
        char = text[index]
        if char == "/" and index + 1 < length and text[index + 1] == "/":
            end = text.find("\n", index)
            end = length if end == -1 else end
            blank(index, end)
            index = end
            continue
        if char == "/" and index + 1 < length and text[index + 1] == "*":
            depth = 1
            end = index + 2
            while end < length and depth:
                if text.startswith("/*", end):
                    depth += 1
                    end += 2
                elif text.startswith("*/", end):
                    depth -= 1
                    end += 2
                else:
                    end += 1
            blank(index, end)
            index = end
            continue
        if char == "r" or (char == "b" and index + 1 < length and text[index + 1] == "r"):
            cursor = index + 1 if char == "r" else index + 2
            hashes = 0
            while cursor < length and text[cursor] == "#":
                hashes += 1
                cursor += 1
            if cursor < length and text[cursor] == '"':
                terminator = '"' + "#" * hashes
                end = text.find(terminator, cursor + 1)
                end = length if end == -1 else end + len(terminator)
                blank(index, end)
                index = end
                continue
        if char == '"':
            end = index + 1
            while end < length:
                if text[end] == "\\":
                    end += 2
                    continue
                if text[end] == '"':
                    end += 1
                    break
                end += 1
            blank(index, end)
            index = end
            continue
        if char == "'":
            end = index + 1
            if end < length and text[end] == "\\":
                if end + 1 < length and text[end + 1] == "u":
                    closing = text.find("}", end + 2)
                    end = length if closing == -1 else closing + 1
                else:
                    end += 2
            else:
                end += 1
            if end < length and text[end] == "'":
                blank(index, end + 1)
                index = end + 1
                continue
        index += 1
    return "".join(out)
