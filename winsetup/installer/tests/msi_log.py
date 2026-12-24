# -*- coding: utf-8 -*-
"""Reads the verbose log of Windows Installer: msiexec /l*v"""

import re
from collections import OrderedDict

HKLM = "HKLM"
HKCU = "HKCU"
ROOTS = {"-2147483646": HKLM, "-2147483647": HKCU}

SERVER_LINE = re.compile(r"^MSI \(s\) \((\w+:\w+)\) \[[\d:]+\]: (.*)$")
STATE = re.compile(r"^(Feature|Component): (.+?); Installed: (\w+);\s+Request: (\w+);\s+Action: (\w+)")
OPERATION = re.compile(r"^Executing op: (\w+)\((.*)\)$")
REG_OPEN_KEY = re.compile(r"^Root=(-?\d+),Key=(.*?),(SecurityDescriptor=.*?)?,BinaryType=")
REG_VALUE = re.compile(r"^(?:Name=(.*?))?,(?:Value=(.*))?,$")


class Session:
  """One product in the log. An upgrade has two: the new product, and the old one that is removed by it."""

  def __init__(self):
    # name -> action: "Local" is installed, "Absent" is removed, "Null" is not touched
    self.features = OrderedDict()
    self.components = OrderedDict()
    # (name of the operation, arguments)
    self.operations = []
    # (root, key, name) -> value
    self.registry_added = OrderedDict()
    self.registry_removed = OrderedDict()
    self._key = None

  def add_operation(self, name, args):
    self.operations.append((name, args))
    if name == "RegOpenKey":
      m = REG_OPEN_KEY.match(args)
      self._key = (ROOTS.get(m.group(1), m.group(1)), m.group(2)) if m else None
    elif name in ("RegAddValue", "RegRemoveValue"):
      m = REG_VALUE.match(args)
      if m and self._key:
        target = self.registry_added if name == "RegAddValue" else self.registry_removed
        target[self._key + (m.group(1),)] = m.group(2)

  def operation_args(self, name):
    return [args for n, args in self.operations if n == name]


class MsiLog:

  def __init__(self, file_path):
    self.path = file_path
    with open(file_path, encoding="utf-16") as f:
      self.lines = f.read().splitlines()

    sessions = OrderedDict()
    self.properties = {}
    self.exit_code = None
    # (kind, status), kind: Installation, Reconfiguration or Removal
    self.results = []
    # (name, return value) in the order of their ends
    self.actions = []
    # names in the order of their starts
    self.started_actions = []
    # path -> what is done with the file
    self.files = OrderedDict()
    self.messages = []
    self.errors = []

    for line in self.lines:
      m = re.match(r"^Action ended [\d:]+: (\w+)\. Return value (\d+)\.", line)
      if m:
        self.actions.append((m.group(1), int(m.group(2))))
        continue
      m = re.match(r"^Action start [\d:]+: (\w+)\.", line)
      if m:
        self.started_actions.append(m.group(1))
        continue
      m = re.match(r"^Property\(S\): (\S+) = (.*)$", line)
      if m:
        self.properties.setdefault(m.group(1), m.group(2))
        continue
      m = re.match(r"^MSI \([sc]\) .*: MainEngineThread is returning (\d+)", line)
      if m:
        self.exit_code = int(m.group(1))
        continue
      m = SERVER_LINE.match(line)
      if not m:
        continue
      thread, text = m.groups()

      m = STATE.match(text)
      if m:
        session = sessions.setdefault(thread, Session())
        kind, name, _, _, action = m.groups()
        # names with underscores are copies that Windows Installer makes for 64-bit components
        if not name.startswith("__"):
          (session.features if kind == "Feature" else session.components)[name] = action
        continue
      m = OPERATION.match(text)
      if m:
        sessions.setdefault(thread, Session()).add_operation(*m.groups())
        continue
      m = re.match(r"^File: (.+?);\s+(.+?);", text)
      if m:
        self.files[m.group(1)] = m.group(2)
        continue
      m = re.match(r"^Product: .+? -- (.*)$", text)
      if m:
        self.messages.append(m.group(1))
        if re.match(r"^Error \d+\.", m.group(1)):
          self.errors.append(m.group(1))
        continue
      m = re.search(r"\b(Installation|Reconfiguration|Removal) success or error status: (\d+)\.", text)
      if m:
        self.results.append((m.group(1), int(m.group(2))))

    self.sessions = list(sessions.values())

  @property
  def main(self):
    return self.sessions[0] if self.sessions else Session()

  def failed_actions(self):
    return [name for name, value in self.actions if value == 3]

  def contains(self, text):
    return any(text in line for line in self.lines)
