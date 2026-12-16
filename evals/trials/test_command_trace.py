"""Synthetic events. All command strings are inert test data."""

import json
import unittest

from command_trace import Command, SerialTrace


def event(kind, **fields):
    return (json.dumps(dict(type=kind, **fields), ensure_ascii=False) + "\n").encode()


def command(number, result):
    outer = dict(id=f"tool-{number}", type="tool_call", tool="exec")
    inner = dict(id=f"step-{number}", type="command_execution", command=result.display)
    return [
        event("item.started", item=outer),
        event("item.started", item=dict(inner, status="in_progress", exit_code=None, aggregated_output="")),
        event("item.completed", item=dict(inner, status="completed" if not result.exit_code else "failed",
                                          exit_code=result.exit_code, aggregated_output=result.output)),
        event("item.completed", item=outer),
    ]


class CommandTests(unittest.TestCase):
    def setUp(self):
        self.calls = [Command("inspect '字符 🐈'", 1, "gap\r\n"), Command("check", 0, "ok\n")]
        self.usage = dict(input_tokens=42, output_tokens=7)
        self.events = [
            event("thread.started", thread_id="thread"),
            event("turn.started"),
            *command(1, self.calls[0]),
            *command(2, self.calls[1]),
            event("item.completed", item=dict(id="last", type="agent_message", text="answer")),
            event("turn.completed", usage=self.usage),
        ]

    def verify(self, events):
        return SerialTrace("thread").check_turn(events, self.calls, "answer")

    def test_complete_and_prefix(self):
        trace = SerialTrace("thread")
        trace.check_prefix(self.events[:6], self.calls[:1])
        trace.check_prefix(self.events[:10], self.calls)
        self.assertEqual(trace.check_turn(self.events, self.calls, "answer"), self.usage)
        with self.assertRaises(ValueError):
            trace.check_prefix(self.events[:10], self.calls)
        self.assertEqual(self.verify(iter(self.events)), self.usage)
        for end in (5, 7, 10, 12):
            with self.assertRaises(ValueError):
                SerialTrace("thread").check_prefix(self.events[:end], self.calls[:1])
        with self.assertRaises(ValueError):
            SerialTrace("thread").check_prefix(self.events[:2], [])

    def test_drop_duplicate_or_reorder(self):
        for i, line in enumerate(self.events):
            with self.subTest(i=i):
                with self.assertRaises(ValueError):
                    self.verify(self.events[:i] + self.events[i+1:])
                with self.assertRaises(ValueError):
                    self.verify(self.events[:i] + [line] + self.events[i:])
                if i:
                    events = self.events.copy()
                    events[i-1], events[i] = events[i], events[i-1]
                    with self.assertRaises(ValueError):
                        self.verify(events)
        with self.assertRaises(ValueError):
            self.verify(self.events[:2] + self.events[6:])

    def test_changed_events(self):
        for i, fields in [
            (2, dict(tool="other")), (3, dict(command="other")), (3, dict(id="tool-1")),
            (4, dict(exit_code=True)), (4, dict(status="completed")), (4, dict(id="other")),
            (5, dict(id="tool-2")), (6, dict(id="step-1")), (7, dict(id="step-1")),
            (8, dict(command="other")), (8, dict(exit_code=False)), (8, dict(exit_code=0.0)),
            (8, dict(exit_code=None)), (8, dict(aggregated_output="ok\r\n")),
            (9, dict(extra=True)), (10, dict(id="tool-2")), (10, dict(text="another")),
        ]:
            with self.subTest(i=i, fields=fields):
                events = self.events.copy()
                item = json.loads(events[i])
                item["item"].update(fields)
                events[i] = (json.dumps(item) + "\n").encode()
                with self.assertRaises(ValueError):
                    self.verify(events)

    def test_malformed_and_wrong_terminal(self):
        for bad in (b"", b"partial", b"{}\n{}\n", b"[]\n", b"\xff\n",
                    b'{"type":"turn.failed","type":"turn.completed","usage":{"input_tokens":1,"output_tokens":1}}\n',
                    b'{"type":"turn.completed","usage":{"input_tokens":0,"input_tokens":1,"output_tokens":1}}\n',
                    self.events[-1].rstrip(),
                    b'{"type":"turn.completed","usage":{"input_tokens":0,"output_tokens":1,"x":NaN}}\n',
                    event("turn.completed", usage=dict(input_tokens=False, output_tokens=7)),
                    event("turn.failed", usage=self.usage), event("error")):
            with self.assertRaises(ValueError):
                self.verify(self.events[:-1] + [bad])
        with self.assertRaises(ValueError):
            SerialTrace("other").check_turn(self.events, self.calls, "answer")
        with self.assertRaises(ValueError):
            SerialTrace("thread").check_turn(self.events, self.calls, "other")

    def test_prior_approval_cannot_be_replaced(self):
        trace = SerialTrace("thread")
        trace.check_prefix(self.events[:6], self.calls[:1])
        renamed = [line.replace(b"tool-1", b"another") for line in self.events]
        self.assertEqual(self.verify(renamed), self.usage)
        with self.assertRaisesRegex(ValueError, "earlier events changed"):
            trace.check_turn(renamed, self.calls, "answer")
        with self.assertRaisesRegex(ValueError, "closed"):
            trace.check_turn(self.events, self.calls, "answer")

    def test_independent_return(self):
        for changed in (Command("check", 0, ""), Command("check", False, "ok\n"),
                        Command("Check", 0, "ok\n"), Command("check", 1, "ok\n")):
            with self.assertRaises(ValueError):
                SerialTrace("thread").check_turn(self.events, [self.calls[0], changed], "answer")


if __name__ == "__main__":
    unittest.main()
