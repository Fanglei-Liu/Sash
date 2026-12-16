"""Inert requests, replies and command events for one serial turn."""

from copy import deepcopy
import json
import unittest

from command_history import SerialHistory
from command_trace import Command
from test_command_trace import command, event


def part(value):
    return dict(type="input_text", text=value)


def pair(number, result):
    key = f"call-{number}"
    request = dict(id=f"request-{number}", type="custom_tool_call", name="exec",
                   namespace="functions", status="completed", input=f"private-{number}", call_id=key)
    body = dict(chunk_id="abcdef", exit_code=result.exit_code, original_token_count=8,
                output=result.output, wall_time_seconds=0.1)
    response = dict(id=f"result-{number}", type="custom_tool_call_output", call_id=key,
                    output=[part("Script completed\nWall time 0.1 seconds\nOutput:\n"),
                            part(json.dumps(body, ensure_ascii=False))])
    return request, response


class HistoryTests(unittest.TestCase):
    def setUp(self):
        self.initial = [
            dict(id="tools", type="additional_tools", role="developer",
                 tools=[dict(type="namespace", tools=[dict(type="custom", name="exec")])]),
            dict(id="guide", type="message", role="developer", content=[part("guide")]),
            dict(id="task", type="message", role="user", content=[part("task")]),
        ]
        self.first = Command("review", 1, "中文 🐈\r\n")
        self.second = Command("verify", 0, "ok\n")
        self.lines = [event("thread.started", thread_id="id"), event("turn.started"),
                      *command(1, self.first), *command(2, self.second)]
        self.items = self.initial + list(pair(1, self.first)) + list(pair(2, self.second))

    def start(self):
        return SerialHistory("id", self.lines[:2], self.initial)

    def dispatch(self):
        history = self.start()
        history.dispatch(self.lines[:2], [self.items[3]], self.first.display)
        return history

    def first_result(self):
        history = self.dispatch()
        self.assertEqual(self.first, history.receive(self.lines[:6], self.items[:5]))
        return history

    def test_full_snapshots_and_nonzero_exit(self):
        history = self.first_result()
        history.dispatch(self.lines[:6], [self.items[5]], self.second.display)
        self.assertEqual(self.second, history.receive(self.lines, self.items))
        usage = dict(input_tokens=20, output_tokens=5)
        lines = self.lines + [event("item.completed", item=dict(id="answer", type="agent_message", text="done")),
                              event("turn.completed", usage=usage)]
        self.assertEqual(history.finish(lines, "done"), usage)
        with self.assertRaises(ValueError):
            history.finish(lines, "done")

    def test_reject_initial_tools_calls_and_changed_start(self):
        for initial in ([], self.items[:5], self.initial * 2, [dict(self.initial[0], tools=[self.items[3]]),
                         self.initial[-1]], [dict(self.initial[-1], role="assistant")]):
            with self.assertRaises(ValueError):
                SerialHistory("id", self.lines[:2], initial)
        with self.assertRaises(ValueError):
            SerialHistory("id", self.lines[:3], self.initial)
        with self.assertRaises(ValueError):
            self.start().dispatch(self.lines[1::-1], [self.items[3]], "review")

    def test_reject_unregistered_batch_or_call(self):
        call = self.items[3]
        for output in ([], [call, self.items[5]], [dict(call, status="in_progress")],
                       [dict(call, id="task")], [dict(call, namespace="other")], [dict(call, name="other")]):
            history = self.start()
            with self.assertRaises(ValueError):
                history.dispatch(self.lines[:2], output, "review")
            with self.assertRaises(ValueError):
                history.dispatch(self.lines[:2], [call], "review")

    def test_reject_missing_extra_changed_or_reordered_inputs(self):
        call, reply = self.items[3:5]
        for tail in ([reply], [reply, call], [call, reply, self.items[5]],
                     [call, reply, dict(type="function_call_output")], [dict(call, input="other"), reply],
                     [call, dict(reply, call_id="other")], [call, dict(reply, id=call["id"])],
                     [call, dict(reply, status="in_progress")], [call, dict(reply, type="function_call_output")]):
            history = self.dispatch()
            with self.assertRaises(ValueError) as caught:
                history.receive(self.lines[:6], self.initial + tail)
            self.assertNotIn("private", str(caught.exception))
            with self.assertRaises(ValueError):
                history.receive(self.lines[:6], self.items[:5])

    def test_reject_replaced_history_including_metadata(self):
        for field in ("chunk", "call", "guide", "elapsed"):
            history = self.first_result()
            history.dispatch(self.lines[:6], [self.items[5]], "verify")
            items = deepcopy(self.items)
            if field == "call":
                items[3]["input"] += " "
            elif field == "guide":
                items[1]["content"][0]["text"] += " "
            elif field == "elapsed":
                items[4]["output"][0]["text"] = items[4]["output"][0]["text"].replace("0.1", "0.2")
            else:
                data = items[4]["output"][1]
                data["text"] = data["text"].replace("abcdef", "123abc")
            with self.assertRaises(ValueError):
                history.receive(self.lines, items)
        history = self.dispatch()
        self.items[3]["input"] += " "
        with self.assertRaises(ValueError):
            history.receive(self.lines[:6], self.items[:5])

    def test_reject_nonterminal_or_conflicting_results(self):
        header, body = self.items[4]["output"]
        data = json.loads(body["text"])
        bad = [[header], [part("prefix" + header["text"]), body], [header, body, part("")],
               [header, part('{"exit_code":1,' + body["text"][1:])], [header, part("{}" + body["text"])]]
        for change in (dict(session_id=1), dict(status="in_progress"), dict(exit_code=True),
                       dict(exit_code=0), dict(output="wrong"), dict(wall_time_seconds=float("inf")),
                       dict(wall_time_seconds=-1), dict(original_token_count=False), dict(chunk_id="")):
            bad.append([header, part(json.dumps(dict(data, **change)))])
        for parts in bad:
            with self.assertRaises(ValueError):
                self.dispatch().receive(self.lines[:6], self.items[:4] + [dict(self.items[4], output=parts)])

    def test_fail_closed_on_late_event_or_pending_command(self):
        for lines in (self.lines[:7], self.lines[:5], self.lines[:5] + [self.lines[5].replace(b"\n", b"\r\n")]):
            with self.assertRaises(ValueError):
                self.first_result().dispatch(lines, [self.items[5]], "verify")
        with self.assertRaises(ValueError):
            self.dispatch().finish(self.lines[:2], "done")
        with self.assertRaises(ValueError):
            self.dispatch().dispatch(self.lines[:2], [self.items[5]], "verify")
        with self.assertRaises(ValueError):
            self.dispatch().receive(self.lines[:5], self.items[:5])
        with self.assertRaises(ValueError):
            self.first_result().dispatch(self.lines[:6], [dict(self.items[5], call_id="call-1")], "verify")


if __name__ == "__main__":
    unittest.main()
