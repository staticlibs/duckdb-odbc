# -*- coding: utf-8 -*-
"""Builds duckdb_odbc.msi from the driver, the setup library and the configuration tool in 'build/release/bin'.
The Power Query connector is downloaded."""

import argparse, ctypes, hashlib, os, shutil, subprocess, sys, urllib.request
from os import path

# Increase the revision to release another installer with the same driver, 99 at most. It can start from 1 again when the
# version of the driver changes.
installer_revision = 1

# WiX 6 and newer need a paid license (Open Source Maintenance Fee) in some cases
wix_version = "5.0.2"
wix_ui_ext = "WixToolset.UI.wixext"

project_dir = path.dirname(path.realpath(__file__))
repo_dir = path.dirname(path.dirname(project_dir))
bin_dir = path.join(repo_dir, "build", "release", "bin")
dist_dir = path.join(project_dir, "dist")
# not the global tool, that can have another version
wix_dir = path.join(project_dir, ".wix", "tool-{}".format(wix_version))
wix_exe = path.join(wix_dir, "wix.exe")
msi_name = "duckdb_odbc.msi"

built_files = ["duckdb_odbc.dll", "duckdb_odbc_setup.dll", "duckdb_odbc_config.exe"]

connector = {
  "url": "https://github.com/motherduckdb/duckdb-power-query-connector/releases/download/v0.2.0/duckdb-power-query-connector.mez",
  "sha256": "d5948e8e07755df3f1cbb25f0602ebd85a8d7918bb913b5ac38f70db1ce42773",
  "file": "duckdb-power-query-connector.mez",
}

# names of the release archives -> names of WiX
architectures = {"amd64": "x64", "arm64": "arm64"}

ignored_checks = [
  # the same version can be installed again on purpose, see MajorUpgrade
  "ICE61",
  # REINSTALLMODE is set on purpose, see duckdb_odbc.wxs
  "ICE40",
  # The Power Query connector goes to the documents of the user who runs the installer, Power BI only looks there.
  # Its component must not be changed: an upgrade would remove the new file together with the old component.
  "ICE38", "ICE64", "ICE91",
]


def fail(message):
  print("ERROR: {}".format(message))
  sys.exit(1)


def run(args, **kwargs):
  res = subprocess.run(args, cwd=project_dir, **kwargs)
  if res.returncode != 0:
    fail("Command failed, code: {}, command: {}".format(res.returncode, " ".join(args)))


def product_version(file_path):
  """The four numbers of the version resource"""
  api = ctypes.WinDLL("version")
  size = api.GetFileVersionInfoSizeW(file_path, None)
  buf = ctypes.create_string_buffer(max(size, 1))
  info = ctypes.c_void_p()
  length = ctypes.c_uint()
  if not (size and api.GetFileVersionInfoW(file_path, 0, size, buf)
      and api.VerQueryValueW(buf, "\\", ctypes.byref(info), ctypes.byref(length))):
    fail("{} has no version, it must be built again".format(file_path))
  # VS_FIXEDFILEINFO
  high, low = (ctypes.c_uint32 * 13).from_address(info.value)[4:6]
  return high >> 16, high & 0xFFFF, low >> 16, low & 0xFFFF


def find_driver_version():
  """The version is set in the build of the driver, see scripts/driver_version.py"""
  versions = {}
  for name in ("duckdb_odbc.dll", "duckdb_odbc_setup.dll"):
    built = path.join(bin_dir, name)
    if not path.exists(built):
      fail("{} not found, see README.md for the build steps".format(built))
    versions[name] = product_version(built)
  if len(set(versions.values())) != 1:
    fail("The files have different versions, they must be built again: {}".format(versions))
  return versions["duckdb_odbc.dll"]


def package_version(driver_version, revision=installer_revision):
  """The version that Windows Installer compares in an upgrade. It has three numbers, 255.255.65535 at most, so the last
  one has the patch of DuckDB, the revision of the driver (one digit) and of the installer (two digits):
  2.1.3.2 with the installer revision 1 becomes 2.1.3201."""
  major, minor, patch, driver_revision = driver_version
  if major > 255 or minor > 255 or patch > 64 or driver_revision > 9 or revision > 99:
    fail("Driver version {} with installer revision {} does not fit into the version of a package".format(driver_version, revision))
  return "{}.{}.{}".format(major, minor, patch * 1000 + driver_revision * 100 + revision)


def sha256(data):
  return hashlib.sha256(data).hexdigest()


def ensure_dist():
  os.makedirs(dist_dir, exist_ok=True)
  # always copied, so the installer cannot get files of an earlier build
  for name in built_files:
    built = path.join(bin_dir, name)
    if not path.exists(built):
      fail("{} not found, see README.md for the build steps".format(built))
    shutil.copyfile(built, path.join(dist_dir, name))

  target = path.join(dist_dir, connector["file"])
  if path.exists(target):
    with open(target, "rb") as f:
      if sha256(f.read()) == connector["sha256"]:
        return
  print("Downloading {} ...".format(connector["url"]))
  with urllib.request.urlopen(connector["url"], timeout=60) as resp:
    data = resp.read()
  if sha256(data) != connector["sha256"]:
    fail("Unexpected SHA-256 of the downloaded file, expected: {}, actual: {}".format(connector["sha256"], sha256(data)))
  with open(target, "wb") as f:
    f.write(data)


def ensure_wix_installed():
  if not path.exists(wix_exe):
    print("Installing WiX Toolset, version: {} ...".format(wix_version))
    if shutil.which("dotnet") is None:
      fail(".NET SDK not found, it is required to install WiX Toolset: https://dotnet.microsoft.com/download")
    run(["dotnet", "tool", "install", "--tool-path", wix_dir, "wix", "--version", wix_version])
  # does nothing if the extension is installed already
  run([wix_exe, "extension", "add", "{}/{}".format(wix_ui_ext, wix_version)])
  print("WiX Toolset is ready, path: {}".format(wix_exe))


def bundle_msi(output, defines, revision=installer_revision, arch="amd64", dist=dist_dir):
  if path.exists(output):
    os.remove(output)
  numbers = find_driver_version()
  driver_version = ".".join(map(str, numbers))
  version = package_version(numbers, revision)
  print("Bundling MSI installer, package version: {}, driver version: {}, path: {} ...".format(version, driver_version, output))
  args = [
    wix_exe,
    "build",
    "-arch", architectures[arch],
    "-ext", wix_ui_ext,
    "-d", "PackageVersion={}".format(version),
    "-d", "DriverVersion={}".format(driver_version),
    "-d", "DistDir={}".format(dist),
  ]
  for define in defines:
    args += ["-d", define]
  run(args + ["-out", output, "duckdb_odbc.wxs"])
  validate = [wix_exe, "msi", "validate"]
  for ice in ignored_checks:
    validate += ["-sice", ice]
  run(validate + [output])
  print("Installer bundled successfully")


if __name__ == "__main__":
  parser = argparse.ArgumentParser(description=__doc__)
  parser.add_argument("--arch", choices=sorted(architectures), default="amd64", help="architecture of the files, default: %(default)s")
  parser.add_argument("--output", default=path.join(project_dir, msi_name), help="path of the MSI file")
  parser.add_argument("--revision", type=int, default=installer_revision, help="revision of the installer, default: %(default)s")
  parser.add_argument("-d", dest="defines", metavar="NAME=VALUE", action="append", default=[], help="WiX variable, see duckdb_odbc.wxs")
  args = parser.parse_args()

  ensure_dist()
  ensure_wix_installed()
  bundle_msi(path.abspath(args.output), args.defines, args.revision, arch=args.arch)
