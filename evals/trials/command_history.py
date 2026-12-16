"""Cross-check a full-history serial exec turn. Never execute or log its contents."""

import json
import math
import re

from command_trace import Command, SerialTrace, invalid_number, parse, require, unique


def freeze(value):
    """Detach an already decoded, duplicate-checked JSON value from its owner."""
    try:
        return json.dumps(value, sort_keys=True, ensure_ascii=False, allow_nan=False).encode()
    except (TypeError, ValueError, RecursionError):
        raise ValueError("invalid history") from None


def text(value):
    return isinstance(value, str) and bool(value.strip())


def text_parts(parts):
    require(isinstance(parts, list) and parts and all(
        isinstance(part, dict) and set(part) == {"type", "text"}
        and part["type"] == "input_text" and isinstance(part["text"], str)
        for part in parts), "invalid text parts")


def register(ids, key):
    require(text(key) and key not in ids, "missing or repeated identifier")
    ids.add(key)


def declarations(tools):
    require(isinstance(tools, list), "invalid tool declarations")
    for tool in tools:
        require(isinstance(tool, dict) and tool.get("type") in ("namespace", "function", "custom"),
                "invalid tool declaration")
        if tool["type"] == "namespace":
            declarations(tool.get("tools"))


def initial_ids(items):
    require(isinstance(items, list), "invalid initial history")
    ids = set()
    user = False
    for index, item in enumerate(items):
        require(isinstance(item, dict), "invalid initial item")
        register(ids, item.get("id"))
        if index == 0 and item.get("type") == "additional_tools":
            require(set(item) == {"id", "type", "role", "tools"} and item["role"] == "developer",
                    "invalid tool declarations")
            declarations(item["tools"])
        else:
            require(set(item) == {"id", "type", "role", "content"} and item["type"] == "message"
                    and item["role"] in ("user", "developer"), "unexpected initial item")
            text_parts(item["content"])
            user |= item["role"] == "user"
    require(user, "missing user input")
    return ids


def terminal(item, call_id, display):
    require(set(item) == {"id", "type", "call_id", "output"}
            and item["type"] == "custom_tool_call_output" and item["call_id"] == call_id,
            "unmatched tool output")
    parts = item["output"]
    text_parts(parts)
    require(len(parts) == 2 and re.fullmatch(
        r"Script completed\nWall time [0-9]+(?:\.[0-9]+)? seconds\nOutput:\n", parts[0]["text"]
    ), "incomplete tool output")
    raw = parts[1]["text"]
    require(raw.startswith("{") and raw.endswith("}"), "invalid tool result")
    try:
        result = json.loads(raw, object_pairs_hook=unique, parse_constant=invalid_number)
    except (ValueError, RecursionError):
        raise ValueError("malformed tool result") from None
    require(set(result) == {"chunk_id", "exit_code", "original_token_count", "wall_time_seconds", "output"},
            "unexpected result fields")
    seconds = result["wall_time_seconds"]
    require(text(result["chunk_id"]) and re.fullmatch("[0-9a-f]+", result["chunk_id"])
            and type(result["exit_code"]) is int and isinstance(result["output"], str)
            and type(result["original_token_count"]) is int and result["original_token_count"] >= 0
            and (type(seconds) is int or (type(seconds) is float and math.isfinite(seconds)))
            and seconds >= 0, "invalid terminal result")
    return Command(display, result["exit_code"], result["output"])


class SerialHistory:
    """One previously authorized exec per round. Any failure closes the session."""

    def __init__(self, thread_id, lines, items):
        self._boundary = tuple(lines)
        require(text(thread_id) and len(self._boundary) == 2
                and parse(self._boundary[0]) == {"type": "thread.started", "thread_id": thread_id}
                and parse(self._boundary[1]) == {"type": "turn.started"}, "wrong starting events")
        self._trace = SerialTrace(thread_id)
        self._ids = initial_ids(items)
        self._prefix = freeze(items)
        self._size = len(items)
        self._calls = set()
        self._commands = []
        self._pending = None
        self._closed = False

    def _begin(self, lines, pending):
        require(not self._closed, "history already closed")
        self._closed = True
        require((self._pending is not None) == pending, "unexpected tool boundary")
        snapshot = tuple(lines)
        require(snapshot[:len(self._boundary)] == self._boundary, "previous events changed")
        return snapshot

    def dispatch(self, lines, output, display):
        """After recording intent, immediately before delivering the tool call."""
        require(self._begin(lines, False) == self._boundary, "unexpected event before dispatch")
        require(isinstance(output, list) and len(output) == 1, "expected one output item")
        call = output[0]
        require(isinstance(call, dict)
                and set(call) == {"id", "type", "call_id", "name", "namespace", "input", "status"}
                and call["type"] == "custom_tool_call" and call["name"] == "exec"
                and call["namespace"] == "functions" and call["status"] == "completed"
                and text(call["input"]) and text(display), "invalid dispatch")
        register(self._ids, call["id"])
        register(self._calls, call["call_id"])
        self._pending = (freeze(call), call["call_id"], display)
        self._closed = False

    def receive(self, lines, items):
        """Before another generation, compare the whole input and the complete event prefix."""
        snapshot = self._begin(lines, True)
        call, call_id, display = self._pending
        require(isinstance(items, list) and len(items) == self._size + 2
                and freeze(items[:-2]) == self._prefix and freeze(items[-2]) == call
                and isinstance(items[-1], dict), "unexpected input history")
        register(self._ids, items[-1].get("id"))
        result = terminal(items[-1], call_id, display)
        self._commands.append(result)
        self._trace.check_prefix(snapshot, self._commands)
        self._prefix = freeze(items)
        self._size = len(items)
        self._boundary = snapshot
        self._pending = None
        self._closed = False
        return result

    def finish(self, lines, answer):
        """At EOF, check final delivery. Return usage for independent reconciliation."""
        snapshot = self._begin(lines, False)
        return self._trace.check_turn(snapshot, self._commands, answer)
