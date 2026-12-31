"""The rules of `android_versions.py`, on classes that are made up.

    python3 -m unittest discover -s scripts -p "*_test.py"
"""

import io
import unittest
from types import SimpleNamespace

from android_versions import VERSION, Table, newer

TABLE = """<api version="4">
<class name="java/lang/Object" since="1"/>
<class name="Manager" since="1"><extends name="java/lang/Object"/>
    <method name="old()V"/><method name="has()Z" since="31"/><field name="NEW" since="33"/></class>
<class name="Special" since="1"><extends name="Manager"/></class>
<class name="Later" since="34"><extends name="java/lang/Object"/><method name="go()V"/></class>
</api>"""


def a_class(*methods, name="App", above=("java/lang/Object",), target=0, handles=()):
    return SimpleNamespace(name=name, above=above, target=target, handles=handles, methods=methods)


def method(name, *references, kind="()V", target=0):
    return name, kind, target, list(references)


class Versions(unittest.TestCase):
    def found(self, *classes):
        return [(method, call) for _, method, call, _ in newer(classes, Table(io.StringIO(TABLE)), 30)]

    def test_what_the_oldest_phone_has_is_right(self):
        self.assertEqual(self.found(a_class(method("run", ("Manager", "old()V"), ("App", "own()V")))), [])

    def test_what_is_newer_is_told_also_of_a_class_that_inherits_it(self):
        calls = [("Manager", "has()Z"), ("Special", "has()Z"), ("Manager", "NEW"), ("Later", None)]
        told = self.found(a_class(method("run", *calls)))
        self.assertEqual(told, [("run", f"{of}.{what}" if what else of) for of, what in calls])

    def test_a_method_may_ask_for_the_version(self):
        self.assertEqual(self.found(a_class(method("run", VERSION, ("Manager", "has()Z")))), [])

    def test_or_ask_one_that_answers_yes_or_no(self):
        question, answer = method("isNew", VERSION, kind="()Z"), method("version", VERSION, kind="()I")
        by_question = method("run", ("App", "isNew()Z"), ("Manager", "has()Z"))
        self.assertEqual(self.found(a_class(question, by_question)), [])
        by_answer = method("run", ("App", "version()I"), ("Manager", "has()Z"))
        self.assertEqual(self.found(a_class(answer, by_answer)), [("run", "Manager.has()Z")])

    def test_whoever_calls_it_may_have_asked(self):
        calls = [("Later", "go()V"), ("Manager", "has()Z")]
        self.assertEqual(self.found(a_class(method("run", *calls, target=34))), [])
        self.assertEqual(self.found(a_class(method("run", *calls, target=33))), [("run", "Later.go()V")])
        outside = a_class(name="App$Way", target=34)
        inside = a_class(method("run", *calls), name="App$Way$1", above=("Later",))
        self.assertEqual(self.found(outside, inside), [])
        self.assertEqual(self.found(inside)[0], ("", "Later"))

    def test_a_lambda_belongs_to_its_method(self):
        within = method("lambda$run$0", ("Manager", "has()Z"))
        self.assertEqual(self.found(a_class(method("run", VERSION), within)), [])
        by_name = a_class(method("run", ("", 0)), handles=[[("Manager", "has()Z")]])
        self.assertEqual(self.found(by_name), [("run", "Manager.has()Z")])


if __name__ == "__main__":
    unittest.main()
