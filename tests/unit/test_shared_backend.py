"""shared/backend: the backend-selection contract reference.

cases.json pins the behaviour every frontend must implement natively
(KDE daemonclient.cpp, Niri daemon.go, COSMIC fishermand.rs, XFCE
core.py/daemon.py). This test checks the Python reference resolver;
per-frontend tests check each native implementation against the same
cases.
"""

import importlib.util
import json
import os
import unittest

REPO = os.path.normpath(os.path.join(os.path.dirname(__file__), "..", ".."))
SHARED = os.path.join(REPO, "shared", "backend")


def _load():
    spec = importlib.util.spec_from_file_location(
        "backend_resolver", os.path.join(SHARED, "resolver.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class BackendCases(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.resolver = _load()
        with open(os.path.join(SHARED, "cases.json"), encoding="utf-8") as fh:
            cls.data = json.load(fh)

    def test_cases_present(self):
        self.assertGreater(len(self.data["cases"]), 0)
        self.assertGreater(len(self.data["socket_cases"]), 0)

    def test_backend_cases(self):
        for case in self.data["cases"]:
            with self.subTest(case["name"]):
                seen = []
                got = self.resolver.resolve_backend(
                    case["env"], bool(case.get("socket_is_socket")),
                    log=lambda var, value: seen.append((var, value)))
                self.assertEqual(case["expect"], got)
                if case.get("log") == "unknown":
                    self.assertEqual(1, len(seen))
                    self.assertEqual("banana", seen[0][1])
                else:
                    self.assertEqual([], seen)

    def test_socket_cases(self):
        for case in self.data["socket_cases"]:
            with self.subTest(case["name"]):
                got = self.resolver.resolve_socket(
                    case["env"], case["interface"],
                    bool(case.get("sibling_exists")))
                self.assertEqual(case["expect"], got)


if __name__ == "__main__":
    unittest.main()
