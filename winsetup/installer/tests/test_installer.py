# -*- coding: utf-8 -*-
"""Installs the MSI with msiexec and checks its verbose log, together with the files and the registry.

The tests need administrator rights. They build packages with other names, which do not touch an installed DuckDB ODBC
driver. The logs are written to 'tests/logs'.

If INSTALLER_TEST_REAL=1 is set, the tests use the real names and the real duckdb_odbc.msi. This is for CI: they refuse
to run if the driver is installed or registered on the machine.
"""

import ctypes, filecmp, os, re, shutil, subprocess, sys, time, unittest, winreg
from concurrent.futures import ThreadPoolExecutor
from os import path

tests_dir = path.dirname(path.realpath(__file__))
sys.path.insert(0, path.dirname(tests_dir))
sys.dont_write_bytecode = True

import create_installer as installer
from msi_log import HKCU, HKLM, MsiLog

real = os.environ.get("INSTALLER_TEST_REAL") == "1"
if real:
  names = {
    "ProductName": "DuckDB ODBC",
    "UpgradeCode": "9f5a6af8-f6e2-11ef-a350-e86a6416a6f5",
    "DirectoryName": "DuckDB",
    "DriverComponentGuid": "3623741A-153B-5EB4-A78C-7BFC12670D82",
    "DriverName": "DuckDB Driver",
    "DsnName": "DuckDB",
  }
else:
  names = {
    "ProductName": "DuckDB ODBC Installer Test",
    "UpgradeCode": "b7c0a3de-51b4-4d0c-8f0e-6a1f3f1f9c42",
    "DirectoryName": "DuckDB ODBC Installer Test",
    "DriverComponentGuid": "5BA4D5AB-511C-5246-A01D-6A30F7E7C47F",
    "DriverName": "DuckDB Installer Test Driver",
    "DsnName": "DuckDB Installer Test",
  }

logs_dir = path.join(tests_dir, "logs")
packages_dir = path.join(tests_dir, "packages")
# the files of the older package
older_dist_dir = path.join(packages_dir, "older_dist")
install_dir = path.join(os.environ["ProgramW6432"], names["DirectoryName"])
custom_dir = path.join(os.environ["ProgramW6432"], names["DirectoryName"] + " Custom")
shortcut = path.join(os.environ["ProgramData"], "Microsoft", "Windows", "Start Menu", "Programs",
  "{} ODBC Configuration.lnk".format(names["DirectoryName"]))

ODBC_KEY = r"SOFTWARE\ODBC"
DRIVER_KEY = ODBC_KEY + r"\ODBCINST.INI" + "\\" + names["DriverName"]
DRIVERS_KEY = ODBC_KEY + r"\ODBCINST.INI\ODBC Drivers"
DSN_KEY = ODBC_KEY + r"\ODBC.INI" + "\\" + names["DsnName"]
DSNS_KEY = ODBC_KEY + r"\ODBC.INI\ODBC Data Sources"
INSTALLER_KEY = "Software\\" + names["DirectoryName"]

DLL = "duckdb_odbc.dll"
FILES = [DLL, "duckdb_odbc_setup.dll", "duckdb_odbc_config.exe"]
CONNECTOR = "duckdb-power-query-connector.mez"
CONNECTOR_COMPONENT = "comp_duckdb_power_query_connector.mez"

ERROR_SUCCESS = 0
ERROR_INSTALL_FAILURE = 1603
ERROR_INSTALL_ALREADY_RUNNING = 1618

msi_dll = ctypes.WinDLL("msi")


class Package:
  def __init__(self, file_name, revision, **bundle_args):
    self.path = path.join(packages_dir, file_name)
    self.revision = revision
    self.bundle_args = bundle_args
    self.version = installer.package_version(driver_version, revision)

  def build(self):
    defines = ["{}={}".format(k, v) for k, v in names.items()]
    installer.bundle_msi(self.path, defines, self.revision, **self.bundle_args)


driver_version = installer.find_driver_version()
current = Package("current.msi", installer.installer_revision)
# the same version, but another product code
rebuilt = Package("rebuilt.msi", installer.installer_revision)
newer = Package("newer.msi", installer.installer_revision + 1)
older = Package("older.msi", installer.installer_revision - 1, dist=older_dist_dir)


def create_older_dist():
  """The driver is another build with the same version, Windows Installer does not replace such files by default"""
  shutil.copytree(installer.dist_dir, older_dist_dir)
  with open(path.join(older_dist_dir, DLL), "ab") as f:
    f.write(b"another build")


def documents_dir():
  buf = ctypes.create_unicode_buffer(260)
  ctypes.windll.shell32.SHGetFolderPathW(None, 5, None, 0, buf)
  return buf.value


connector_path = path.join(documents_dir(), "Power BI Desktop", "Custom Connectors", CONNECTOR)


def installed_products():
  """Product code -> version, for all installed products with the upgrade code of the tests"""
  res = {}
  upgrade_code = "{" + names["UpgradeCode"].upper() + "}"
  code = ctypes.create_unicode_buffer(39)
  while msi_dll.MsiEnumRelatedProductsW(upgrade_code, 0, len(res), code) == ERROR_SUCCESS:
    version = ctypes.create_unicode_buffer(64)
    size = ctypes.c_uint(64)
    msi_dll.MsiGetProductInfoW(code.value, "VersionString", version, ctypes.byref(size))
    res[code.value] = version.value
  return res


def read_registry(root, key):
  """All values of the key and of the keys below it: (key, name) -> value. None if the key does not exist."""
  try:
    handle = winreg.OpenKey(root, key, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY)
  except FileNotFoundError:
    return None
  res = {(key, None): None}
  with handle:
    subkeys, values, _ = winreg.QueryInfoKey(handle)
    for i in range(values):
      name, value, _ = winreg.EnumValue(handle, i)
      res[(key, name)] = value
    for name in [winreg.EnumKey(handle, i) for i in range(subkeys)]:
      res.update(read_registry(root, key + "\\" + name) or {})
  return res


def registry_values(key, root=winreg.HKEY_LOCAL_MACHINE):
  values = read_registry(root, key)
  if values is None:
    return None
  return {name: value for (k, name), value in values.items() if k == key and name is not None}


def read_odbc_registry():
  """The keys that are shared by all drivers are left out if they are empty: Windows Installer removes empty keys"""
  values = read_registry(winreg.HKEY_LOCAL_MACHINE, ODBC_KEY) or {}
  for key in (DSNS_KEY, DRIVERS_KEY, ODBC_KEY + r"\ODBC.INI", ODBC_KEY + r"\ODBCINST.INI", ODBC_KEY):
    if [k for k, _ in values if k == key or k.startswith(key + "\\")] == [key]:
      del values[(key, None)]
  return values


def set_dsn_value(name, value):
  with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, DSN_KEY, 0, winreg.KEY_SET_VALUE | winreg.KEY_WOW64_64KEY) as key:
    winreg.SetValueEx(key, name, 0, winreg.REG_SZ, value)


def msiexec(log_path, action, target, **properties):
  """Runs msiexec without windows, returns its log"""
  command = 'msiexec {} "{}" /qn /norestart /l*v "{}"'.format(action, target, log_path)
  for name, value in properties.items():
    command += ' {}="{}"'.format(name, value)
  deadline = time.time() + 120
  while True:
    code = subprocess.run(command, timeout=300).returncode
    # Windows can install only one product at a time, on CI it can be an update
    if code != ERROR_INSTALL_ALREADY_RUNNING or time.time() > deadline:
      break
    time.sleep(3)
  log = MsiLog(log_path)
  if log.exit_code != code:
    raise AssertionError("msiexec returned {}, but the log has {}: {}".format(code, log.exit_code, log_path))
  return log


def remove_products(log_name):
  for code in installed_products():
    msiexec(path.join(logs_dir, log_name + ".log"), "/x", code)


def setUpModule():
  if not ctypes.windll.shell32.IsUserAnAdmin():
    raise RuntimeError("Administrator rights are required")
  if real and (installed_products() or read_registry(winreg.HKEY_LOCAL_MACHINE, DRIVER_KEY) is not None
      or read_registry(winreg.HKEY_LOCAL_MACHINE, DSN_KEY) is not None or path.exists(install_dir)):
    raise RuntimeError("DuckDB ODBC driver exists on this machine, the tests would remove it. Run them without INSTALLER_TEST_REAL.")

  for d in (logs_dir, packages_dir):
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
  installer.ensure_dist()
  create_older_dist()
  installer.ensure_wix_installed()
  to_build = [rebuilt, newer, older]
  if real:
    current.path = path.join(installer.project_dir, installer.msi_name)
  else:
    to_build.append(current)
    # left by a run that was stopped
    remove_products("setup")
  with ThreadPoolExecutor(2) as pool:
    list(pool.map(Package.build, to_build))


class InstallerTest(unittest.TestCase):
  maxDiff = None

  def setUp(self):
    self.log_count = 0
    self.odbc_before = read_odbc_registry()
    self.assertEqual({}, installed_products())
    self.addCleanup(self.clean_up)

  def clean_up(self):
    """Every test ends with the removal of the product, nothing can be left"""
    for code in installed_products():
      log = self.msiexec("cleanup", "/x", code)
      self.assert_success(log, "Removal")
    self.assert_not_installed()

  def msiexec(self, step, action, target, **properties):
    self.log_count += 1
    name = "{}-{}-{}.log".format(self._testMethodName, self.log_count, step)
    self.log = msiexec(path.join(logs_dir, name), action, target, **properties)
    return self.log

  def install(self, package, **properties):
    log = self.msiexec("install", "/i", package.path, **properties)
    self.assert_success(log, "Installation")
    self.assertEqual(package.version, log.properties["ProductVersion"])
    self.assertEqual({log.properties["ProductCode"]: package.version}, installed_products())
    return log

  # checks of a log

  def assert_success(self, log, kind):
    self.assertEqual(ERROR_SUCCESS, log.exit_code, log.path)
    self.assertEqual((kind, 0), log.results[-1], log.path)
    self.assertEqual([], log.failed_actions(), log.path)
    self.assertEqual([], log.errors, log.path)
    # it is only started by the last page of the user interface
    self.assertFalse(log.contains("Doing action: postinstall"), log.path)

  def assert_failure(self, log, action):
    self.assertEqual(ERROR_INSTALL_FAILURE, log.exit_code, log.path)
    self.assertEqual(("Installation", ERROR_INSTALL_FAILURE), log.results[-1], log.path)
    self.assertIn(action, log.failed_actions(), log.path)

  def assert_registry_written(self, log, folder):
    """The log has all the values that ODBC needs"""
    dll = path.join(folder, DLL)
    expected = {
      (HKLM, DRIVER_KEY, "Driver"): dll,
      (HKLM, DRIVER_KEY, "Setup"): path.join(folder, "duckdb_odbc_setup.dll"),
      (HKLM, DRIVER_KEY, "UsageCount"): "#1",
      (HKLM, DRIVERS_KEY, names["DriverName"]): "Installed",
      (HKLM, DSN_KEY, "Driver"): dll,
      (HKLM, DSNS_KEY, names["DsnName"]): names["DriverName"],
    }
    added = log.main.registry_added
    self.assertEqual(expected, {k: added.get(k) for k in expected}, log.path)

  # checks of the machine

  def assert_installed(self, folder=install_dir, database=":memory:", **settings):
    for name in FILES:
      self.assertTrue(filecmp.cmp(path.join(installer.dist_dir, name), path.join(folder, name), shallow=False), name)
    self.assertTrue(path.exists(shortcut))
    dll = path.join(folder, DLL)
    self.assertEqual(dll, registry_values(DRIVER_KEY)["Driver"])
    self.assertEqual("Installed", registry_values(DRIVERS_KEY)[names["DriverName"]])
    self.assertEqual(dict(settings, Driver=dll, database=database), registry_values(DSN_KEY))
    self.assertEqual(names["DriverName"], registry_values(DSNS_KEY)[names["DsnName"]])

  def assert_not_installed(self):
    self.assertEqual({}, installed_products())
    self.assertEqual(self.odbc_before, read_odbc_registry())
    self.assertIsNone(registry_values(INSTALLER_KEY, winreg.HKEY_CURRENT_USER))
    for p in (install_dir, custom_dir, shortcut):
      self.assertFalse(path.exists(p), p)

  # tests

  def test_package_versions_are_ordered(self):
    # the driver version and the revision of the installer, each one is an upgrade of the one before
    releases = [((2, 1, 0, 0), 1), ((2, 1, 0, 0), 2), ((2, 1, 0, 1), 1), ((2, 1, 1, 0), 1), ((2, 1, 9, 9), 99),
      ((2, 1, 10, 0), 1), ((2, 6, 0, 0), 1), ((2, 10, 0, 0), 1), ((3, 0, 0, 0), 1), ((255, 255, 64, 9), 99)]
    versions = [tuple(map(int, installer.package_version(*release).split("."))) for release in releases]
    self.assertEqual(sorted(set(versions)), versions)
    self.assertLess(versions[-1], (255, 255, 65536))
    for too_big in ((256, 0, 0, 0), (2, 256, 0, 0), (2, 1, 65, 0), (2, 1, 0, 10)):
      self.assertRaises(SystemExit, installer.package_version, too_big)

  def test_registered_driver_is_not_followed(self):
    """The directory of a driver that was not installed by the package is not used for a new installation"""
    if real:
      self.skipTest("The test changes the registration of the driver")
    os.makedirs(custom_dir)
    self.addCleanup(self.assert_not_installed)
    self.addCleanup(shutil.rmtree, custom_dir)
    with winreg.CreateKeyEx(winreg.HKEY_LOCAL_MACHINE, DRIVER_KEY, 0, winreg.KEY_SET_VALUE | winreg.KEY_WOW64_64KEY) as key:
      winreg.SetValueEx(key, "Driver", 0, winreg.REG_SZ, path.join(custom_dir, DLL))
    log = self.install(current)
    self.assertEqual({path.join(install_dir, f) for f in FILES}, set(log.files))
    self.assertEqual([], os.listdir(custom_dir))
    self.assert_installed(install_dir)
    self.msiexec("remove", "/x", current.path)

  def test_install_and_remove(self):
    log = self.install(current)
    self.assertEqual({"odbc": "Local", "powerbi": "Null"}, log.main.features)
    self.assertEqual("Null", log.main.components.pop(CONNECTOR_COMPONENT))
    self.assertEqual({"Local"}, set(log.main.components.values()))
    self.assertEqual({path.join(install_dir, f): "To be installed" for f in FILES}, log.files)
    self.assertEqual(len(FILES), len(log.main.operation_args("FileCopy")))
    self.assertEqual(1, len(log.main.operation_args("ShortcutCreate")))
    self.assert_registry_written(log, install_dir)
    self.assertEqual(":memory:", log.main.registry_added[(HKLM, DSN_KEY, "database")])
    self.assertNotIn("WIX_UPGRADE_DETECTED", log.properties)
    self.assert_installed()
    self.assertFalse(path.exists(connector_path) and self.connector_is_ours())

    # settings that were added by the user are removed too
    set_dsn_value("threads", "2")
    log = self.msiexec("remove", "/x", current.path)
    self.assert_success(log, "Removal")
    self.assertEqual({"odbc": "Absent", "powerbi": "Null"}, log.main.features)
    self.assertEqual(len(FILES), len(log.main.operation_args("FileRemove")))
    self.assertEqual(1, len(log.main.operation_args("ShortcutRemove")))
    for key, name in ((DRIVER_KEY, "Driver"), (DRIVERS_KEY, names["DriverName"]), (DSN_KEY, "Driver"), (DSNS_KEY, names["DsnName"])):
      self.assertIn((HKLM, key, name), log.main.registry_removed)
    self.assert_not_installed()

  def connector_is_ours(self):
    return filecmp.cmp(path.join(installer.dist_dir, CONNECTOR), connector_path, shallow=False)

  def test_power_query_connector(self):
    if path.exists(connector_path):
      self.skipTest("The connector is installed already: {}".format(connector_path))
    log = self.install(current, ADDLOCAL="ALL")
    self.assertEqual({"odbc": "Local", "powerbi": "Local"}, log.main.features)
    self.assertEqual({"Local"}, set(log.main.components.values()))
    self.assertEqual("To be installed", log.files[connector_path])
    self.assertTrue(self.connector_is_ours())

    # the choice is kept by an upgrade
    log = self.install(newer)
    self.assertEqual("Local", log.main.features["powerbi"])
    self.assertTrue(self.connector_is_ours())

    log = self.msiexec("remove", "/x", newer.path)
    self.assert_success(log, "Removal")
    self.assertFalse(path.exists(connector_path))

  def test_connection(self):
    self.install(current)
    set_dsn_value("threads", "3")
    # in another process, because the driver would stay loaded
    script = """
      $ErrorActionPreference = 'Stop'
      $conn = New-Object System.Data.Odbc.OdbcConnection 'DSN={};'
      $conn.Open()
      $cmd = $conn.CreateCommand()
      $cmd.CommandText = "select version() || ' ' || current_setting('threads')"
      $cmd.ExecuteScalar()
      $conn.Close()
    """.format(names["DsnName"])
    ps = subprocess.run(["powershell", "-NoProfile", "-Command", script], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120)
    # a driver that is not a release can have a suffix
    duckdb_version = ".".join(map(str, driver_version[:3]))
    self.assertRegex(ps.stdout.decode("utf-8", "replace").strip(), r"^v{}(-\S+)? 3$".format(re.escape(duckdb_version)))

  def test_custom_directory(self):
    log = self.install(current, INSTALLFOLDER=custom_dir)
    self.assertEqual({path.join(custom_dir, f) for f in FILES}, set(log.files))
    self.assert_registry_written(log, custom_dir)
    self.assert_installed(custom_dir)

    # an upgrade stays there
    log = self.install(newer)
    self.assert_registry_written(log, custom_dir)
    self.assert_installed(custom_dir)
    self.assertFalse(path.exists(install_dir))

    log = self.msiexec("repair", "/famus", newer.path)
    self.assert_success(log, "Reconfiguration")
    self.assert_registry_written(log, custom_dir)
    self.assert_installed(custom_dir)

  def test_custom_directory_can_be_changed(self):
    self.install(current, INSTALLFOLDER=custom_dir)
    self.install(newer, INSTALLFOLDER=install_dir)
    self.assert_installed(install_dir)
    self.assertFalse(path.exists(custom_dir))

  def assert_upgrade(self, old_code, package):
    """Upgrades to the package, the data source has to stay as it is"""
    log = self.install(package)
    self.assertEqual(old_code, log.properties["WIX_UPGRADE_DETECTED"])
    self.assertEqual("Null", log.main.components["comp_odbc.ini_database"])
    self.assertNotIn((HKLM, DSN_KEY, "database"), log.main.registry_added)
    self.assert_registry_written(log, install_dir)

    # the new product is installed before the old one is removed
    order = [name for name in log.started_actions if name in ("InstallExecute", "RemoveExistingProducts")]
    self.assertEqual(["InstallExecute", "RemoveExistingProducts"], order[:2], log.path)
    self.assertEqual(2, len(log.sessions), log.path)
    old = log.sessions[1]
    self.assertEqual("Absent", old.features["odbc"])
    self.assertEqual({"Null"}, set(old.components.values()), log.path)
    self.assertEqual({}, old.registry_removed)
    self.assertEqual([], old.operation_args("FileRemove"))
    return log

  def test_upgrade_keeps_settings(self):
    old = self.install(current)
    set_dsn_value("database", r"C:\test.db")
    set_dsn_value("threads", "2")
    log = self.assert_upgrade(old.properties["ProductCode"], newer)
    self.assertNotEqual(old.properties["ProductCode"], log.properties["ProductCode"])
    self.assert_installed(database=r"C:\test.db", threads="2")

  def test_upgrade_replaces_driver_with_same_version(self):
    old = self.install(older)
    self.assertFalse(filecmp.cmp(path.join(installer.dist_dir, DLL), path.join(install_dir, DLL), shallow=False))
    set_dsn_value("database", r"C:\test.db")
    set_dsn_value("threads", "2")
    self.assert_upgrade(old.properties["ProductCode"], current)
    self.assert_installed(database=r"C:\test.db", threads="2")

  def test_same_version_is_replaced(self):
    old = self.install(current)
    set_dsn_value("threads", "2")
    self.assert_upgrade(old.properties["ProductCode"], rebuilt)
    self.assert_installed(threads="2")

  def test_downgrade_is_refused(self):
    self.install(newer)
    products = installed_products()
    log = self.msiexec("downgrade", "/i", current.path)
    self.assert_failure(log, "LaunchConditions")
    self.assertEqual(list(products), [log.properties["WIX_DOWNGRADE_DETECTED"]])
    self.assertIn("A later version of {} is already installed. Setup will now exit.".format(names["ProductName"]), log.messages)
    self.assertEqual([], log.main.operations)
    self.assertEqual(products, installed_products())
    self.assert_installed()

  def test_repair(self):
    self.install(current)
    set_dsn_value("database", r"C:\test.db")
    set_dsn_value("threads", "2")
    set_dsn_value("Driver", "wrong")
    os.remove(path.join(install_dir, DLL))
    log = self.msiexec("repair", "/famus", current.path)
    self.assert_success(log, "Reconfiguration")
    self.assertEqual("Reinstall", log.main.features["odbc"])
    self.assertEqual("To be installed", log.files[path.join(install_dir, DLL)])
    self.assertEqual("Null", log.main.components["comp_odbc.ini_database"])
    self.assert_registry_written(log, install_dir)
    self.assert_installed(database=r"C:\test.db", threads="2")

  def test_failure_is_rolled_back(self):
    # a directory in the place of the last file
    blocked = path.join(install_dir, "duckdb_odbc_setup.dll")
    os.makedirs(blocked)
    self.addCleanup(self.assert_not_installed)
    self.addCleanup(shutil.rmtree, install_dir)
    log = self.msiexec("install", "/i", current.path)
    self.assert_failure(log, "InstallExecute")
    self.assertEqual(["1301"], [re.match(r"Error (\d+)", e).group(1) for e in log.errors])
    self.assertIn("Installation failed.", log.messages)
    self.assertIn("To be installed", log.files.values())
    self.assertEqual([path.basename(blocked)], os.listdir(install_dir))
    self.assertEqual({}, installed_products())
    self.assertEqual(self.odbc_before, read_odbc_registry())


if __name__ == "__main__":
  unittest.main(verbosity=2)
