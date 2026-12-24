# -*- coding: utf-8 -*-
"""Builds duckdb_odbc.msi from the driver, the setup library and the configuration tool in 'build/release/bin'.
The Power Query connector is downloaded."""

import argparse, hashlib, os, re, shutil, subprocess, sys, urllib.request
from os import path

# Increase the revision to release another installer with the same driver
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


def find_duckdb_version():
  """Three numbers. The driver has the DuckDB of libduckdb-sys: 1.20100.0 has DuckDB 2.1.0"""
  with open(path.join(repo_dir, "Cargo.lock"), encoding="utf-8") as f:
    m = re.search(r'name = "libduckdb-sys"\nversion = "\d+\.(\d+)\.', f.read())
  if not m:
    fail("Cannot find the version of libduckdb-sys in Cargo.lock")
  number = int(m.group(1))
  return "{}.{}.{}".format(number // 10000, number // 100 % 100, number % 100)


def find_driver_version():
  """Four numbers. A release sets OVERRIDE_GIT_DESCRIBE or has a tag, other builds use the version of DuckDB."""
  described = os.environ.get("OVERRIDE_GIT_DESCRIBE", "").strip()
  if not described:
    try:
      res = subprocess.run(["git", "describe", "--tags", "--exact-match", "--match", "v*.*.*.*"], cwd=repo_dir,
        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
      described = res.stdout.decode("utf-8").strip() if res.returncode == 0 else ""
    except FileNotFoundError:
      pass
  if described:
    m = re.match(r"v?(\d+)\.(\d+)\.(\d+)(?:\.(\d+))?(?![\d.])", described)
    if not m:
      fail("Cannot get the driver version from: {}".format(described))
    return ".".join(n or "0" for n in m.groups())
  return find_duckdb_version() + ".0"


driver_version = find_driver_version()


def package_version(revision=installer_revision):
  """2.0.1.0 becomes 201.0.1. Windows Installer ignores the fourth number."""
  major, minor, patch, driver_revision = [int(p) for p in driver_version.split(".")]
  first = major * 100 + minor * 10 + patch
  if minor > 9 or patch > 9 or first > 255:
    fail("Version {} does not fit into the version of a package, its first number can be 255 at most".format(driver_version))
  return "{}.{}.{}".format(first, driver_revision, revision)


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


def bundle_msi(output, defines, revision=installer_revision, source="duckdb_odbc.wxs", arch="amd64", dist=dist_dir):
  if path.exists(output):
    os.remove(output)
  version = package_version(revision)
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
  run(args + ["-out", output, source])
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
