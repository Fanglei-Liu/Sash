"""Check a private, serial Codex event stream against independent command records.

Only for the single-turn profile in README.md. No commands, files or network
requests are executed. Keep the inputs private. The error messages intentionally
omit command text, outputs and IDs.
"""

from dataclasses import dataclass
import json


@dataclass(frozen=True)
class Command:
    """Expected display string from dispatch and the separate terminal result."""

    display: str
    exit_code: int
    output: str


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate event field")
        result[key] = value
    return result


def invalid_number(_):
    raise ValueError("invalid number")


def parse(line):
    require(isinstance(line, bytes) and line.endswith(b"\n") and b"\n" not in line[:-1],
            "expected one complete JSON line")
    try:
        event = json.loads(line.decode("utf-8"), object_pairs_hook=unique, parse_constant=invalid_number)
    except (ValueError, RecursionError):
        raise ValueError("malformed event") from None
    require(isinstance(event, dict), "invalid event")
    return event


class _Events:
    def __init__(self, lines, thread_id):
        self.lines = iter(lines)
        self.ids = set()
        require(isinstance(thread_id, str) and thread_id.strip(), "missing thread ID")
        require(self.take() == {"type": "thread.started", "thread_id": thread_id}, "wrong thread")
        require(self.take() == {"type": "turn.started"}, "expected turn start")

    def take(self):
        line = next(self.lines, None)
        require(line is not None, "incomplete trace")
        return parse(line)

    def end(self):
        for _ in self.lines:
            raise ValueError("extra event")

    def item(self, stage, kind, expected_id=None):
        event = self.take()
        item = event.get("item")
        require(set(event) == {"type", "item"} and event["type"] == stage
                and isinstance(item, dict) and item.get("type") == kind, "unexpected item")
        key = item.get("id")
        require(isinstance(key, str) and key.strip(), "missing item ID")
        if expected_id is None:
            require(key not in self.ids, "reused item ID")
            self.ids.add(key)
        else:
            require(key == expected_id, "mismatched item ID")
        return item

    def command(self, expected):
        require(isinstance(expected, Command) and isinstance(expected.display, str)
                and expected.display.strip() and type(expected.exit_code) is int
                and isinstance(expected.output, str), "invalid command record")
        outer = self.item("item.started", "tool_call")
        require(set(outer) == {"id", "type", "tool"} and outer["tool"] == "exec", "unexpected tool")
        start = self.item("item.started", "command_execution")
        require(start == dict(id=start["id"], type="command_execution", command=expected.display,
                              status="in_progress", exit_code=None, aggregated_output=""),
                "mismatched command start")
        end = self.item("item.completed", "command_execution", start["id"])
        status = "completed" if expected.exit_code == 0 else "failed"
        require(type(end.get("exit_code")) is int and end == dict(
            start, status=status, exit_code=expected.exit_code, aggregated_output=expected.output
        ), "mismatched command result")
        require(self.item("item.completed", "tool_call", outer["id"]) == outer, "changed tool")


class SerialTrace:
    """One thread. Every snapshot must preserve all previously approved lines."""

    def __init__(self, thread_id):
        self._thread = thread_id
        self._prefix = ()
        self._closed = False

    def _commands(self, lines, commands):
        require(not self._closed, "trace already closed")
        self._closed = True  # Neither an invalid snapshot nor a final one can be retried.
        snapshot = tuple(lines)
        require(snapshot[:len(self._prefix)] == self._prefix, "earlier events changed")
        events = _Events(snapshot, self._thread)
        for command in commands:
            events.command(command)
        require(events.ids, "no commands")
        self._prefix = snapshot
        return events

    def check_prefix(self, lines, commands):
        """Check a complete snapshot at a command boundary, before another call."""
        self._commands(lines, commands).end()
        self._closed = False

    def check_turn(self, lines, commands, answer):
        """After EOF, check final delivery and return usage for separate reconciliation."""
        events = self._commands(lines, commands)
        item = events.item("item.completed", "agent_message")
        require(isinstance(answer, str) and answer.strip() and
                item == dict(id=item["id"], type="agent_message", text=answer), "wrong final answer")
        turn = events.take()
        usage = turn.get("usage")
        require(set(turn) == {"type", "usage"} and turn["type"] == "turn.completed"
                and isinstance(usage, dict) and all(type(usage.get(k)) is int and usage[k] >= 0
                                                    for k in ("input_tokens", "output_tokens")),
                "missing turn completion")
        events.end()
        return usage
